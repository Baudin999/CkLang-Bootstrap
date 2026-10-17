using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A list stored inline, as the layout layer lays it out: its live length first, then its elements. A list literal
/// writes where the list lies, an index reads one scalar element or writes one element, an append writes at the live
/// length, and a loop or a copy reads the live length and each element below it. Every offset, stride and width is the
/// layout layer's answer.
/// </summary>
public sealed class ListTranslation(IStoredTranslation stored)
{
    private readonly Counting _counting = new(stored.Frame);

    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;

    /// <summary>
    /// `[a, b]` or `"ab"` written at <paramref name="at"/>: its length the count of its elements, and each element written
    /// as a T at its offset, a string's bytes as the constants the checker decoded. A list from any other value does not
    /// lower yet.
    /// </summary>
    public void Fill(HirExpression value, ListType type, MirLocation at)
    {
        IReadOnlyList<Action<MirLocation>> elements = value switch
        {
            HirList literal => [.. literal.Elements.Select(element => (Action<MirLocation>)(place => Frame.Body.Store(element, type.Element, place)))],
            HirString text => [.. State.Bytes(text).Select(each =>
                (Action<MirLocation>)(place => Frame.Builder.Emit(new MirPut(stored.Scalar(text.Span, type.Element, place), Frame.Constant(each)))))],
            _ => throw NotLowered.At(value),
        };

        var list = Stored(at, type);
        Frame.Builder.Emit(new MirPut(Length(list), Frame.Constant(elements.Count)));
        foreach (var (write, index) in elements.Select((write, index) => (write, index)))
        {
            write(Element(list, Frame.Constant(index), value.Span));
        }
    }

    /// <summary>`xs[i]`: the load of the scalar element at i.</summary>
    public MirLoad Read(HirIndex index) => stored.Loaded(index.Span, State.TypeOf(index), Place(index));

    /// <summary>Where the element `xs[i]` names lies, once i is checked to lie below the live length.</summary>
    public MirLocation Place(HirIndex index)
    {
        var list = List(index.Target);
        var at = Frame.Body.Translate(index.Index);
        Frame.Builder.Emit(new MirCheckRead(at, Length(list)));
        return Element(list, at, index.Span);
    }

    /// <summary>`xs[i] with mut value;`: the value written as element i. A write into a field does not lower yet.</summary>
    public void Write(HirWrite write)
    {
        if (write.Target is not HirIndex target)
        {
            throw NotLowered.At(write.Target);
        }

        var list = List(target.Target);
        var at = Frame.Body.Translate(target.Index);
        Reserved(list, Frame.MayWrite([write.Value]) ? Frame.Kept(at) : at, write.Value, target.Span);
    }

    /// <summary>`xs with mut xs ++ [a, b];`: each element written at the live length, read again for each, so each appends.</summary>
    public void Append(HirAppend append)
    {
        var list = List(append.Target);
        foreach (var element in append.Added.Elements)
        {
            Reserved(list, LiveLength(element.Span, list), element, element.Span);
        }
    }

    /// <summary>
    /// The list of <paramref name="type"/> at <paramref name="from"/> copied to <paramref name="to"/>: its live length,
    /// then each element below it.
    /// </summary>
    public void Copy(MirLocation from, MirLocation to, ListType type, HirSpan at)
    {
        var source = Stored(from, type);
        var destination = Stored(to, type);
        var length = LiveLength(at, source);
        Frame.Builder.Emit(new MirPut(Length(destination), length));
        _counting.Run(at, () => length, index => stored.Copy(Element(source, index, at), Element(destination, index, at), type.Element, at));
    }

    /// <summary>
    /// <paramref name="value"/> written as element <paramref name="at"/> of <paramref name="list"/>, in source order: the
    /// element checked to be writable, which raises past the live length or past the capacity, then the value converted
    /// to the element's type, or located when it is stored in bytes, then the element made writable, which appends at the
    /// live length, and the value written or copied in. The length grows only once the value is held, so the value reads
    /// the list as it was.
    /// </summary>
    private void Reserved(StoredList list, MirOperand at, HirExpression value, HirSpan span)
    {
        var type = list.Type.Element;
        var length = Length(list);
        var capacity = list.Layout.Capacity;
        Frame.Builder.Emit(new MirCheckWrite(at, length, capacity));
        var element = Element(list, at, span);
        if (Frame.Layouts.IsScalar(type))
        {
            var written = Frame.Body.Converted(value, type);
            Frame.Builder.Emit(new MirReserveWrite(at, length, capacity));
            Frame.Builder.Emit(new MirPut(stored.Scalar(span, type, element), written));
        }
        else
        {
            var from = stored.Located(value, type);
            Frame.Builder.Emit(new MirReserveWrite(at, length, capacity));
            stored.Copy(from, element, type, span);
        }
    }

    /// <summary>The list <paramref name="place"/> names, an index's or a loop's.</summary>
    public StoredList List(HirExpression place) => Stored(stored.Place(place), (ListType)State.TypeOf(place));

    /// <summary>The live length of a list, read into a temporary.</summary>
    public MirOperand LiveLength(HirSpan at, StoredList list) => Frame.Temporary(at, State.Int, Live(list));

    /// <summary>The load of the live length of a list.</summary>
    public MirLoad Live(StoredList list) => new(Length(list));

    /// <summary>
    /// The loop variable <paramref name="variable"/>, and how each iteration binds it to the element at an index, which
    /// the loop keeps below the live length: a scalar read into its word, and a record copied into its bytes.
    /// </summary>
    public Action<MirOperand> Each(HirLoopVariable variable, StoredList list, HirSpan iterable)
    {
        var type = list.Type.Element;
        if (Frame.Layouts.IsScalar(type))
        {
            var word = Frame.Bind(variable, variable.Span, variable.Name.Text, type);
            return index => Frame.Assign(word, stored.Loaded(variable.Span, type, Element(list, index, iterable)));
        }

        var local = Frame.BindAt(variable, Frame.StoredLocal(variable.Name.Text, type));
        return index => stored.Copy(Element(list, index, iterable), local, type, variable.Span);
    }

    private StoredList Stored(MirLocation at, ListType type) => new(at, type, (BoundedLayout)Frame.Layouts.Of(type));

    private static MirPlace Length(StoredList list)
    {
        var (offset, format) = list.Layout.Length;
        return list.At.Scalar(offset, format);
    }

    /// <summary>Where element <paramref name="at"/> lies; <paramref name="span"/> is the access a refusal names.</summary>
    private static MirLocation Element(StoredList list, MirOperand at, HirSpan span) => at.Accept(new ElementPlace(list.At, list.Layout, span));
}
