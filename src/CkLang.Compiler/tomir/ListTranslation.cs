using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A list stored inline, as the layout layer lays it out: its live length first, then its elements. A list literal
/// writes where the list lies, an index reads or writes one scalar element, and a loop reads the live length and each
/// element below it. Every offset, stride and width is the layout layer's answer.
/// </summary>
public sealed class ListTranslation(IStoredTranslation stored)
{
    private FunctionState State => stored.State;

    /// <summary>
    /// `[a, b]` written at <paramref name="at"/>: its length the count of the literal's elements and each element written
    /// as a T at its offset. A list from any other value does not lower yet.
    /// </summary>
    public void Fill(HirExpression value, ListType type, Aggregate at)
    {
        if (value is not HirList literal)
        {
            throw NotLowered.At(value);
        }

        var list = Stored(at, type);
        State.Builder.Emit(new MirPut(Length(list), FunctionState.Constant(literal.Elements.Count)));
        foreach (var (element, index) in literal.Elements.Select((element, index) => (element, index)))
        {
            stored.Store(element, type.Element, Element(list, FunctionState.Constant(index)));
        }
    }

    /// <summary>`xs[i]`: the scalar element at i, once i is checked to lie below the live length, into a temporary.</summary>
    public MirOperand Read(HirIndex index)
    {
        var list = List(index.Target);
        var at = State.Body.Translate(index.Index);
        State.Builder.Emit(new MirCheckRead(at, Length(list)));
        return State.Layouts.IsScalar(list.Type.Element) ? Loaded(index.Span, list, at) : throw NotLowered.At(index);
    }

    /// <summary>
    /// `xs[i] with mut value;`: the value converted to the element's type, then element i made writable, which appends
    /// at the live length, then written.
    /// </summary>
    public void Write(HirIndex target, HirExpression value)
    {
        var list = List(target.Target);
        var at = State.Body.Translate(target.Index);
        var written = State.Converted(value, list.Type.Element);
        State.Builder.Emit(new MirReserveWrite(at, Length(list), list.Layout.Capacity));
        State.Builder.Emit(new MirPut(Scalar(list, at), written));
    }

    /// <summary>The list <paramref name="place"/> names, an index's or a loop's.</summary>
    public StoredList List(HirExpression place) => Stored(stored.Place(place), (ListType)State.Program.TypeOf(place));

    /// <summary>The live length of a list, read into a temporary.</summary>
    public MirOperand LiveLength(HirSpan at, StoredList list) => State.Temporary(at, State.Program.Int, new MirLoad(Length(list)));

    /// <summary>
    /// The loop variable <paramref name="variable"/>, and how each iteration binds it to the element at a counter, which
    /// the loop keeps below the live length: a scalar read into its word, and a record copied into its bytes.
    /// </summary>
    public Action<MirLocal> Each(HirLoopVariable variable, StoredList list)
    {
        var type = list.Type.Element;
        if (State.Layouts.IsScalar(type))
        {
            var word = State.Bind(variable, variable.Span, variable.Name.Text, type);
            return counter => State.Assign(word, Loaded(variable.Span, list, new MirRead(counter)));
        }

        var local = new Aggregate(State.BindStored(variable, variable.Name.Text, type));
        return counter => stored.Copy(Element(list, new MirRead(counter)), local, type, variable.Span);
    }

    /// <summary>The scalar element at <paramref name="at"/>, read into a temporary.</summary>
    private MirOperand Loaded(HirSpan span, StoredList list, MirOperand at) =>
        State.Temporary(span, list.Type.Element, new MirLoad(Scalar(list, at)));

    private StoredList Stored(Aggregate at, ListType type) => new(at, type, (BoundedLayout)State.Layouts.Of(type));

    private static MirPlace Length(StoredList list)
    {
        var (offset, format) = list.Layout.Length;
        return list.At.Scalar(offset, format);
    }

    /// <summary>Where element <paramref name="at"/> lies.</summary>
    private static Aggregate Element(StoredList list, MirOperand at) => at.Accept(new ElementPlace(list.At, list.Layout));

    /// <summary>The place of the scalar element <paramref name="at"/>.</summary>
    private MirPlace Scalar(StoredList list, MirOperand at) => Element(list, at).Scalar(0, State.Layouts.Stored(list.Type.Element));
}
