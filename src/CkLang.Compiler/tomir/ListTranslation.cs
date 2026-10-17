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
    /// <summary>
    /// The slot each element a `mut for` walks lies at in the list it walks, by the loop variable that names it where it
    /// lies, for a loop whose body may change that list's shape.
    /// </summary>
    private readonly Dictionary<HirNode, (StoredList List, MirOperand At)> _walked = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// The list each comprehension being built writes and the word that counts what it yielded, the innermost on top,
    /// which its yields extend.
    /// </summary>
    private readonly Stack<(StoredList List, MirLocal Count)> _collecting = new();

    private readonly Counting _counting = new(stored.Frame);

    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;

    /// <summary>
    /// `[a, b]` or `"ab"` written at <paramref name="at"/>: its length the count of its elements, the slots past them
    /// zeroed, and each element written as a T at its offset, a string's bytes as the constants the checker decoded. A
    /// comprehension starts empty, every slot zeroed, its loop yields each element it keeps at the count in a word, and
    /// the live length is that count once the loop ends. A list from any other value does not lower yet.
    /// </summary>
    public void Fill(HirExpression value, ListType type, MirLocation at)
    {
        if (value is HirCollect collect)
        {
            var built = Stored(at, type);
            Start(built, 0, value.Span);
            var count = _counting.Counter(value.Span);
            _collecting.Push((built, count));
            Frame.Body.Statements([collect.Loop]);
            _collecting.Pop();
            Frame.Builder.Emit(new MirPut(Length(built), new MirRead(count)));
            return;
        }

        IReadOnlyList<Action<MirLocation>> elements = value switch
        {
            HirList literal => [.. literal.Elements.Select(element => (Action<MirLocation>)(place => Frame.Body.Store(element, type.Element, place)))],
            HirString text => [.. State.Bytes(text).Select(each =>
                (Action<MirLocation>)(place => stored.Put(text.Span, type.Element, place, Frame.Constant(each))))],
            _ => throw NotLowered.At(value),
        };

        var list = Stored(at, type);
        Start(list, elements.Count, value.Span);
        foreach (var (write, index) in elements.Select((write, index) => (write, index)))
        {
            write(Element(list, Frame.Constant(index), value.Span));
        }
    }

    /// <summary>The live length of <paramref name="list"/> set to <paramref name="count"/>, and every slot past it zeroed.</summary>
    private void Start(StoredList list, int count, HirSpan span)
    {
        Frame.Builder.Emit(new MirPut(Length(list), Frame.Constant(count)));
        if (count < list.Layout.Capacity)
        {
            Frame.Builder.Emit(new MirZero(Element(list, Frame.Constant(count), span), (list.Layout.Capacity - count) * list.Layout.Stride));
        }
    }

    /// <summary>
    /// A comprehension's yield: its element written at the count of the innermost comprehension, then the count counts
    /// it. The checker measured the most elements the comprehension yields against the list's capacity, so no yield
    /// checks it. Nothing reads the list while its loop runs: a value that reads the place it is written into is built
    /// in a copy of its own first, as <see cref="Aliases"/> finds by the names the checker resolved. So the live length
    /// stays in the word until the loop ends.
    /// </summary>
    public void Yield(HirYield yield)
    {
        var (list, count) = _collecting.Peek();
        Frame.Body.Store(yield.Value!, list.Type.Element, Element(list, new MirRead(count), yield.Span));
        _counting.Count(count);
    }

    /// <summary>`xs[i]`: the load of the scalar element at i.</summary>
    public MirLoad Read(HirIndex index) => stored.Loaded(index.Span, State.TypeOf(index), stored.Place(index));

    /// <summary>
    /// Where the element <paramref name="slot"/> names lies, in the list at <paramref name="list"/>, once its index is
    /// checked to lie inside the capacity. A read checks it as a read; a <paramref name="write"/> keeps the index from
    /// the expressions after it, checks it as a write and adds the slot to its path.
    /// </summary>
    public MirLocation Slot(HirIndex slot, MirLocation list, WritePath? write)
    {
        var holder = Stored(list, (ListType)State.TypeOf(slot.Target));
        var at = Frame.Body.Before(write?.Later ?? [], _ => Frame.Body.Translate(slot.Index));
        Check(at, holder.Layout.Capacity, write is null ? RaiseKind.ReadOutsideBounds : RaiseKind.WriteOutsideBounds, slot.Span);
        write?.Slots.Add((holder, at));
        return Element(holder, at, slot.Span);
    }

    /// <summary>The live length of <paramref name="list"/> grown to cover the slot <paramref name="at"/>, which a write wrote.</summary>
    public void Grow(StoredList list, MirOperand at) => Frame.Builder.Emit(new MirGrow(at, Length(list)));

    /// <summary>
    /// `mut xs with xs ++ [a, b];`: the live length L read once and L + n checked to lie inside the capacity, element k
    /// written at L + k, then the live length set to L + n. The append holds its list, so no element changes L.
    /// </summary>
    public void Append(HirAppend append)
    {
        var list = List(append.Target);
        var added = append.Added.Elements;
        var length = LiveLength(append.Span, list);
        Check(length, Math.Max(list.Layout.Capacity - added.Count + 1, 0), RaiseKind.WriteOutsideBounds, append.Span);
        var first = Element(list, length, append.Span);
        var root = State.Written(append);
        foreach (var (element, index) in added.Select((element, index) => (element, index)))
        {
            stored.Written(element, list.Type.Element, first.Inner(index * list.Layout.Stride), root);
        }

        Frame.Builder.Emit(new MirExtend(length, added.Count, Length(list)));
    }

    /// <summary>
    /// Raises <paramref name="kind"/> unless the index <paramref name="at"/> lies below <paramref name="capacity"/>, a
    /// check that claims it of the access at <paramref name="access"/>. Whether the check runs is the proofs' answer.
    /// </summary>
    private void Check(MirOperand at, int capacity, RaiseKind kind, HirSpan access) =>
        Frame.Builder.Emit(new MirCheckBound(at, capacity, kind, Frame.Source(access)));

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

    /// <summary>The list <paramref name="place"/> names, an index's or a loop's.</summary>
    public StoredList List(HirExpression place) => Stored(stored.Place(place), (ListType)State.TypeOf(place));

    /// <summary>The live length of a list, read into a temporary.</summary>
    public MirOperand LiveLength(HirSpan at, StoredList list) => Frame.Temporary(at, State.Int, Live(list));

    /// <summary>The load of the live length of a list.</summary>
    public MirLoad Live(StoredList list) => new(Length(list));

    /// <summary>
    /// The loop variable of <paramref name="head"/>, and how each iteration binds it to the element at an index, which
    /// the loop keeps below the live length. A `mut for` names the element where it lies, as a match binding names its
    /// subject's place, so a write of it writes the slot. A plain `for` reads a scalar into its word and copies a record
    /// into its bytes.
    /// </summary>
    public Action<MirOperand> Each(HirOver head, StoredList list)
    {
        var (variable, iterable, type) = (head.Value, head.Iterable.Span, list.Type.Element);
        if (head.Mut is not null)
        {
            var reshaped = State.Reshapes(head);
            return index =>
            {
                if (reshaped)
                {
                    _walked[variable] = (list, index);
                }

                Frame.BindAt(variable, Element(list, index, iterable));
            };
        }

        if (type.Scalar)
        {
            var word = Frame.Bind(variable, variable.Span, variable.Name.Text, type);
            return index => Frame.Assign(word, stored.Loaded(variable.Span, type, Element(list, index, iterable)));
        }

        var local = Frame.BindAt(variable, Frame.StoredLocal(variable.Name.Text, type));
        return index => stored.Copy(Element(list, index, iterable), local, type);
    }

    /// <summary>
    /// The slot of the element <paramref name="name"/> names where a `mut for` walks it, which a write grows the list to
    /// cover, or null for any other name. A slot of a list the body keeps the shape of lies below the live length read
    /// at the start, so it is null there too.
    /// </summary>
    public (StoredList List, MirOperand At)? Walked(HirName name) => _walked.TryGetValue(State.Binding(name), out var slot) ? slot : null;

    private StoredList Stored(MirLocation at, ListType type) => new(at, type, (BoundedLayout)Frame.Layouts.Of(type));

    /// <summary>The live length of <paramref name="list"/>, which never passes its capacity.</summary>
    private static MirPlace Length(StoredList list)
    {
        var (offset, format) = list.Layout.Length;
        return list.At.Scalar(offset, format) with { Most = list.Layout.Capacity };
    }

    /// <summary>Where element <paramref name="at"/> lies; <paramref name="span"/> is the access a refusal names.</summary>
    private static MirLocation Element(StoredList list, MirOperand at, HirSpan span) => at.Accept(new ElementPlace(list.At, list.Layout, span));
}
