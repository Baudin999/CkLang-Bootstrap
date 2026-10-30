using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A list stored in bytes: its live length and its elements. Every slot inside the capacity may be read or written, and
/// the live length is the highest slot written plus one. A slot no one wrote holds zero, read as its type: a list
/// literal zeroes the slots past its elements, and a copy copies the slots past the source's live length as the zeroes
/// they are, so no list holds what its memory held before. An index reads one scalar element or writes one element, an
/// append writes at the live length, a loop reads the live length and each element below it. A slot is the index step
/// to it, and the live length the length step.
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
    /// zeroed, and each element written as a T in its slot, a string's bytes as the constants the checker decoded. A
    /// comprehension starts empty, every slot zeroed, its loop yields each element it keeps at the count in a word, and
    /// the live length is that count once the loop ends. Every other list is a place, a call, a choice or a coercion,
    /// which the stored translation writes before it reaches here.
    /// </summary>
    public void Fill(HirExpression value, ListType type, MirPlace at)
    {
        if (value is HirCollect collect)
        {
            var built = Stored(at, type);
            Start(built, 0);
            var count = _counting.Counter(State.Int);
            _collecting.Push((built, count));
            Frame.Body.Statements([collect.Loop]);
            _collecting.Pop();
            Frame.Builder.Emit(new MirPut(Length(built), new MirRead(count)));
            return;
        }

        IReadOnlyList<Action<MirPlace>> elements = value switch
        {
            HirList literal => [.. literal.Elements.Select(element => (Action<MirPlace>)(place => Frame.Body.Store(element, type.Element, place)))],
            HirString text => [.. State.Bytes(text).Select(each =>
                (Action<MirPlace>)(place => stored.Put(type.Element, place, Frame.Constant(each, type.Element))))],
            _ => throw new InvalidOperationException($"compiler bug: a list is filled from {value.GetType().Name}, which is no literal"),
        };

        var list = Stored(at, type);
        Start(list, elements.Count);
        foreach (var (write, index) in elements.Select((write, index) => (write, index)))
        {
            write(Element(list, Frame.Constant(index, State.Int)));
        }
    }

    /// <summary>The live length of <paramref name="list"/> set to <paramref name="count"/>, and every slot past it zeroed.</summary>
    private void Start(StoredList list, int count)
    {
        Frame.Builder.Emit(new MirPut(Length(list), Frame.Constant(count, State.Int)));
        if (count < list.Type.StoredCapacity)
        {
            Frame.Builder.Emit(new MirZero(list.At, count));
        }
    }

    /// <summary>
    /// A comprehension's yield: its element written at the count of the innermost comprehension, then the count counts
    /// it. The checker measured the most elements the comprehension yields against the list's capacity, so no yield
    /// checks it, and the count, which never passes the capacity, carries no claim that it fits Int. Nothing reads the
    /// list while its loop runs: a value that reads the place it is written into is built in a copy of its own first,
    /// as <see cref="Aliases"/> finds by the names the checker resolved. So the live length stays in the word until the
    /// loop ends.
    /// </summary>
    public void Yield(HirYield yield)
    {
        var (list, count) = _collecting.Peek();
        Frame.Body.Store(yield.Value!, list.Type.Element, Element(list, new MirRead(count)));
        Frame.Assign(count, new MirLeaf(FloorOperation.Add, State.Int.Format, [new MirRead(count), Frame.Constant(1, State.Int)], null));
    }

    /// <summary>`xs[i]`: the load of the scalar element at i.</summary>
    public MirLoad Read(HirIndex index) => stored.Loaded(State.TypeOf(index), stored.Place(index));

    /// <summary>
    /// Where the element <paramref name="slot"/> names lies, in the list at <paramref name="list"/>, once its index is
    /// checked to lie inside the capacity. A read checks it as a read; a <paramref name="write"/> keeps the index from
    /// the expressions after it, checks it as a write and adds the slot to its path.
    /// </summary>
    public MirPlace Slot(HirIndex slot, MirPlace list, WritePath? write)
    {
        var holder = Stored(list, (ListType)State.TypeOf(slot.Target));
        var at = Frame.Body.Before(write?.Later ?? [], _ => Frame.Body.Translate(slot.Index));
        var step = Step(holder, at);
        Frame.Builder.Emit(new MirCheckBound(step, write is null ? RaiseKind.ReadOutsideBounds : RaiseKind.WriteOutsideBounds, slot.Span.Id));
        write?.Slots.Add((holder, at));
        return holder.At.Index(step);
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
        var length = LiveLength(list);
        var first = Step(list, length);
        Frame.Builder.Emit(new MirCheckBound(first, RaiseKind.WriteOutsideBounds, append.Span.Id) { Appends = added.Count });
        var root = State.Written(append);
        foreach (var (element, index) in added.Select((element, index) => (element, index)))
        {
            stored.Written(element, list.Type.Element, list.At.Index(first with { Past = index }), root);
        }

        Frame.Builder.Emit(new MirExtend(length, added.Count, Length(list)));
    }

    /// <summary>The list <paramref name="place"/> names, an index's or a loop's.</summary>
    public StoredList List(HirExpression place) => Stored(stored.Place(place), (ListType)State.TypeOf(place));

    /// <summary>The live length of a list, read into a temporary.</summary>
    public MirOperand LiveLength(StoredList list) => Frame.Temporary(State.Int, Live(list));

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
        var (variable, type) = (head.Value, list.Type.Element);
        if (head.Mut is not null)
        {
            var reshaped = State.Reshapes(head);
            return index =>
            {
                if (reshaped)
                {
                    _walked[variable] = (list, index);
                }

                Frame.BindAt(variable, Element(list, index));
            };
        }

        if (type.Scalar)
        {
            var word = Frame.Bind(variable, type);
            return index => Frame.Assign(word, stored.Loaded(type, Element(list, index)));
        }

        var local = Frame.BindAt(variable, Frame.StoredLocal(LocalName.Of(variable), type));
        return index => stored.Copy(Element(list, index), local);
    }

    /// <summary>
    /// The slot of the element <paramref name="name"/> names where a `mut for` walks it, which a write grows the list to
    /// cover, or null for any other name. A slot of a list the body keeps the shape of lies below the live length read
    /// at the start, so it is null there too.
    /// </summary>
    public (StoredList List, MirOperand At)? Walked(HirName name) => _walked.TryGetValue(State.Binding(name), out var slot) ? slot : null;

    private static StoredList Stored(MirPlace at, ListType type) => new(at, type);

    /// <summary>The live length of <paramref name="list"/>, an Int that never passes its capacity.</summary>
    private MirPlace Length(StoredList list) => list.At.Length(Frame.Id(State.Int));

    /// <summary>The step to the slot of <paramref name="list"/> that <paramref name="at"/>, a word or a constant, names.</summary>
    private MirIndex Step(StoredList list, MirOperand at) => new(at, Frame.Id(list.Type), Frame.Id(list.Type.Element));

    /// <summary>Where element <paramref name="at"/> of <paramref name="list"/> lies.</summary>
    private MirPlace Element(StoredList list, MirOperand at) => list.At.Index(Step(list, at));
}
