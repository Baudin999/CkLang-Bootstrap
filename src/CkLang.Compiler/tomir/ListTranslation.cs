using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A list stored inline, as the layout layer lays it out: its live length first, then its elements. Every slot inside
/// the capacity may be read or written, and the live length is the highest slot written plus one. A slot no one wrote
/// holds zero, read as its type: a list literal zeroes the slots past its elements, and a copy zeroes the slots past
/// the source's live length, so no list holds what its memory held before. An index reads one scalar element or writes
/// one element, an append writes at the live length, a loop reads the live length and each element below it. Every
/// offset, stride and width is the layout layer's answer.
/// </summary>
public sealed class ListTranslation(IStoredTranslation stored)
{
    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;

    /// <summary>
    /// `[a, b]` or `"ab"` written at <paramref name="at"/>: its length the count of its elements, the slots past them
    /// zeroed, and each element written as a T at its offset, a string's bytes as the constants the checker decoded. A
    /// list from any other value does not lower yet.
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
        if (elements.Count < list.Layout.Capacity)
        {
            Frame.Builder.Emit(new MirZero(Element(list, Frame.Constant(elements.Count), value.Span),
                (list.Layout.Capacity - elements.Count) * list.Layout.Stride));
        }

        foreach (var (write, index) in elements.Select((write, index) => (write, index)))
        {
            write(Element(list, Frame.Constant(index), value.Span));
        }
    }

    /// <summary>`xs[i]`: the load of the scalar element at i.</summary>
    public MirLoad Read(HirIndex index) => stored.Loaded(index.Span, State.TypeOf(index), Place(index));

    /// <summary>Where the element `xs[i]` names lies, once i is checked to lie inside the capacity.</summary>
    public MirLocation Place(HirIndex index)
    {
        var list = List(index.Target);
        var at = Frame.Body.Translate(index.Index);
        Check(at, list.Layout.Capacity, RaiseKind.ReadOutsideBounds);
        return Element(list, at, index.Span);
    }

    /// <summary>`mut place with value;` for a place stored in bytes or inside them: the value written where the place lies.</summary>
    public void Write(HirWrite write) =>
        Write(write.Target, [write.Value], at => Written(State.TypeOf(write.Target), at, write.Value, write.Target.Span));

    /// <summary>
    /// A write of <paramref name="place"/>, a name stored in bytes, a field or a slot, by <paramref name="write"/> where it
    /// lies, whose <paramref name="values"/> run after the indexes on its path. Then each list on the path grows to cover
    /// its slot, outermost first, since a write inside `rows[2]` writes slot 2 of `rows`.
    /// </summary>
    public void Write(HirExpression place, IReadOnlyList<HirExpression> values, Action<MirLocation> write)
    {
        var path = new List<(StoredList List, MirOperand At)>();
        write(Path(place, values, path));
        foreach (var (each, index) in path)
        {
            Frame.Builder.Emit(new MirGrow(index, Length(each)));
        }
    }

    /// <summary>
    /// `mut xs with xs ++ [a, b];`: the live length L read once and L + n checked to lie inside the capacity, element k
    /// written at L + k, then the live length set to L + n. The append holds its list, so no element changes L.
    /// </summary>
    public void Append(HirAppend append)
    {
        var list = List(append.Target);
        var added = append.Added.Elements;
        var length = LiveLength(append.Span, list);
        Check(length, Math.Max(list.Layout.Capacity - added.Count + 1, 0), RaiseKind.WriteOutsideBounds);
        var first = Element(list, length, append.Span);
        foreach (var (element, index) in added.Select((element, index) => (element, index)))
        {
            Written(list.Type.Element, first.Inner(index * list.Layout.Stride), element, element.Span);
        }

        Frame.Builder.Emit(new MirExtend(length, added.Count, Length(list)));
    }

    /// <summary>
    /// The slot <paramref name="slot"/> of a write, added to <paramref name="path"/> after the slots outside it: the list
    /// it lies in, and its index checked to lie inside the capacity. The path runs in source order, outermost first, and
    /// each index on it is kept from <paramref name="later"/>, the expressions that run after it, should they write.
    /// </summary>
    private void Slot(HirIndex slot, IReadOnlyList<HirExpression> later, List<(StoredList List, MirOperand At)> path)
    {
        var list = Stored(Path(slot.Target, [slot.Index, .. later], path), (ListType)State.TypeOf(slot.Target));
        var at = Frame.Body.Before(later, _ => Frame.Body.Translate(slot.Index));
        Check(at, list.Layout.Capacity, RaiseKind.WriteOutsideBounds);
        path.Add((list, at));
    }

    /// <summary>
    /// Raises <paramref name="kind"/> unless the index <paramref name="at"/> lies below <paramref name="capacity"/>. A
    /// constant the compiler sees lies inside needs no check; one outside keeps it, and raises.
    /// </summary>
    private void Check(MirOperand at, int capacity, RaiseKind kind)
    {
        if (at is not MirConstant { Value: var known } || known < 0 || known >= capacity)
        {
            Frame.Builder.Emit(new MirCheckBound(at, capacity, kind));
        }
    }

    /// <summary>
    /// Where <paramref name="place"/>, on the path of a write, lies: a slot as <see cref="Slot"/> finds it, a field of
    /// where its target lies, and a root where it is stored.
    /// </summary>
    private MirLocation Path(HirExpression place, IReadOnlyList<HirExpression> later, List<(StoredList List, MirOperand At)> path)
    {
        if (place is HirIndex slot)
        {
            Slot(slot, later, path);
            var (list, at) = path[^1];
            return Element(list, at, slot.Span);
        }

        return place is HirField field ? stored.Records.Place(field, Path(field.Target, later, path)) : stored.Place(place);
    }

    /// <summary>
    /// The copy of the list of <paramref name="type"/> at <paramref name="from"/> to <paramref name="to"/>: its live length
    /// and the elements below it copied, the bytes before its elements and a stride for each count of the source's live
    /// length, and the rest of its layout zeroed, so the destination holds no slot of what it held before.
    /// </summary>
    public MirCopy Copy(MirLocation from, MirLocation to, ListType type)
    {
        var source = Stored(from, type);
        return new MirCopy(from, to, source.Layout.Size, Length(source), source.Layout.Stride, source.Layout.ItemsOffset);
    }

    /// <summary>
    /// <paramref name="value"/> written as the element of <paramref name="type"/> at <paramref name="element"/>, checked
    /// already to lie inside the capacity: the value converted to the element's type, or located when it is stored in
    /// bytes, then written or copied in. The caller sets the live length after, so the value reads the list as it was.
    /// </summary>
    private void Written(CkType type, MirLocation element, HirExpression value, HirSpan span)
    {
        if (Frame.Layouts.IsScalar(type))
        {
            Frame.Builder.Emit(new MirPut(stored.Scalar(span, type, element), Frame.Body.Converted(value, type)));
        }
        else
        {
            stored.Copy(stored.Located(value, type), element, type);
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
        return index => stored.Copy(Element(list, index, iterable), local, type);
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
