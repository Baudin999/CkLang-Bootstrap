using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A list of scalars stored inline in its local's bytes, as the layout layer lays it out: its live length first, then its
/// elements. A list literal writes into the local its `let` binds, an index reads or writes one element, and a loop
/// reads the live length and each element below it. Every offset, stride and width is the layout layer's answer.
/// </summary>
public sealed class ListTranslation(FunctionState state)
{
    /// <summary>
    /// `let name: List&lt;T, N&gt; = [a, b];`: the local <paramref name="binding"/> names, its length the count of the
    /// literal's elements and each element converted to T at its offset. A list from any other value does not lower yet.
    /// </summary>
    public void Let(HirBinding binding, ListType type)
    {
        if (binding.Value is not HirList literal)
        {
            throw NotLowered.At(binding.Value);
        }

        var list = Stored(state.BindStored(binding, binding.Span, binding.Name.Text, type, [type.Element]), type);
        state.Builder.Emit(new MirPut(Length(list), FunctionState.Constant(literal.Elements.Count)));
        foreach (var (element, index) in literal.Elements.Select((element, index) => (element, index)))
        {
            var value = state.Converted(element, type.Element);
            state.Builder.Emit(new MirPut(Element(list, FunctionState.Constant(index)), value));
        }
    }

    /// <summary>`xs[i]`: the element at i, once i is checked to lie below the live length, into a temporary.</summary>
    public MirOperand Read(HirIndex index)
    {
        var list = List(index.Target);
        var at = state.Body.Translate(index.Index);
        state.Builder.Emit(new MirCheckRead(at, Length(list)));
        return Loaded(index.Span, list.Type.Element, Element(list, at));
    }

    /// <summary>
    /// `xs[i] with mut value;`: the value converted to the element's type, then element i made writable, which appends
    /// at the live length, then written.
    /// </summary>
    public void Write(HirIndex target, HirExpression value)
    {
        var list = List(target.Target);
        var at = state.Body.Translate(target.Index);
        var written = state.Converted(value, list.Type.Element);
        state.Builder.Emit(new MirReserveWrite(at, Length(list), list.Layout.Capacity));
        state.Builder.Emit(new MirPut(Element(list, at), written));
    }

    /// <summary>The list <paramref name="place"/> names, an index's or a loop's.</summary>
    public ListLocal List(HirExpression place) => Stored(state.Place(place), (ListType)state.Program.TypeOf(place));

    /// <summary>The live length of a list, read into a temporary.</summary>
    public MirOperand LiveLength(HirSpan at, ListLocal list) => Loaded(at, state.Program.Int, Length(list));

    /// <summary>The element of a list at <paramref name="counter"/>, which a loop keeps below the live length, into a temporary.</summary>
    public MirOperand ElementAt(HirSpan at, ListLocal list, MirLocal counter) =>
        Loaded(at, list.Type.Element, Element(list, new MirRead(counter)));

    private MirOperand Loaded(HirSpan at, CkType type, MirPlace place) => state.Temporary(at, type, new MirLoad(place));

    private ListLocal Stored(MirLocal local, ListType type) => new(local, type, (BoundedLayout)state.Layouts.Of(type));

    private static MirPlace Length(ListLocal list)
    {
        var (offset, format) = list.Layout.Length;
        return new MirPlace(list.Local, offset, null, 0, format);
    }

    /// <summary>The place of element <paramref name="at"/>.</summary>
    private MirPlace Element(ListLocal list, MirOperand at) =>
        at.Accept(new ElementPlace(list.Local, list.Layout, state.Layouts.Stored(list.Type.Element)));
}
