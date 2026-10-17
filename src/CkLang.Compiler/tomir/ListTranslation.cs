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

        var local = state.BindList(binding, binding.Span, binding.Name.Text, type);
        state.Builder.Emit(new MirPut(Length(local, type), FunctionState.Constant(literal.Elements.Count)));
        foreach (var (element, index) in literal.Elements.Select((element, index) => (element, index)))
        {
            var value = state.Body.Converted(element, type.Element);
            state.Builder.Emit(new MirPut(Element(local, type, FunctionState.Constant(index)), value));
        }
    }

    /// <summary>`xs[i]`: the element at i, once i is checked to lie below the live length, into a temporary.</summary>
    public MirOperand Read(HirIndex index)
    {
        var (local, type) = List(index.Target);
        var at = state.Body.Translate(index.Index);
        state.Builder.Emit(new MirCheckRead(at, Length(local, type)));
        return Loaded(index.Span, type.Element, Element(local, type, at));
    }

    /// <summary>
    /// `xs[i] with mut value;`: the value converted to the element's type, then element i made writable, which appends
    /// at the live length, then written.
    /// </summary>
    public void Write(HirIndex target, HirExpression value)
    {
        var (local, type) = List(target.Target);
        var at = state.Body.Translate(target.Index);
        var written = state.Body.Converted(value, type.Element);
        state.Builder.Emit(new MirReserveWrite(at, Length(local, type), Layout(type).Capacity));
        state.Builder.Emit(new MirPut(Element(local, type, at), written));
    }

    /// <summary>The list <paramref name="place"/> names, an index's or a loop's: its local, and its type.</summary>
    public (MirLocal Local, ListType Type) List(HirExpression place) => (state.Body.Place(place), (ListType)state.Program.TypeOf(place));

    /// <summary>The live length of a list, read into a temporary.</summary>
    public MirOperand LiveLength(HirSpan at, (MirLocal Local, ListType Type) list) =>
        Loaded(at, state.Program.Int, Length(list.Local, list.Type));

    /// <summary>The element of a list at <paramref name="counter"/>, which a loop keeps below the live length, into a temporary.</summary>
    public MirOperand ElementAt(HirSpan at, (MirLocal Local, ListType Type) list, MirLocal counter) =>
        Loaded(at, list.Type.Element, Element(list.Local, list.Type, new MirRead(counter)));

    private MirOperand Loaded(HirSpan at, CkType type, MirPlace place)
    {
        var result = state.NewLocal(at, null, type);
        state.Builder.Emit(new MirAssign(result, new MirLoad(place)));
        return new MirRead(result);
    }

    private MirPlace Length(MirLocal local, ListType type)
    {
        var (offset, format) = Layout(type).Length;
        return new MirPlace(local, offset, null, 0, format);
    }

    /// <summary>The place of element <paramref name="at"/>.</summary>
    private MirPlace Element(MirLocal local, ListType type, MirOperand at) =>
        at.Accept(new ElementPlace(local, Layout(type), state.Layouts.Stored(type.Element)));

    private BoundedLayout Layout(ListType type) => (BoundedLayout)state.Layouts.Of(type);
}
