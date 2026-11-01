using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A list stored in bytes: its occupancy bits, one per slot, and its slots. Every slot inside the capacity may be read
/// or written, and a write fills it: its bit is set. A slot no one wrote holds zero, read as its type: a list literal
/// and a comprehension zero the slots past their elements, and a copy copies every slot, so no list holds what its
/// memory held before. An index reads one scalar element or writes one element, an append writes at the first empty
/// slot, and a loop visits each filled slot. A slot is the index step to it.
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
    /// `[a, b]` or `"ab"` written at <paramref name="at"/>: its first slots filled, one per element, every other slot
    /// empty and zeroed, and each element written as a T in its slot, a string's bytes as the constants the checker
    /// decoded. A comprehension starts empty, every slot zeroed, and its loop appends each element it keeps. Every other
    /// list is a place, a call, a choice or a coercion, which the stored translation writes before it reaches here.
    /// </summary>
    public void Fill(HirExpression value, ListType type, MirPlace at)
    {
        if (value is HirCollect collect)
        {
            var built = Stored(at, type);
            Start(built, 0);
            _collecting.Push((built, _counting.Counter(State.Int)));
            Frame.Body.Statements([collect.Loop]);
            _collecting.Pop();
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

    /// <summary>The first <paramref name="count"/> slots of <paramref name="list"/> filled, every other empty, and every slot past them zeroed.</summary>
    private void Start(StoredList list, int count)
    {
        Frame.Builder.Emit(new MirOccupy(list.At, count));
        if (count < list.Type.StoredCapacity)
        {
            Frame.Builder.Emit(new MirZero(list.At, count));
        }
    }

    /// <summary>
    /// A comprehension's yield, which appends its element: the comprehension's list starts empty and nothing else
    /// writes it while its loop runs, so the first empty slot is the count of what it yielded. The element is written
    /// there and fills it, then the count counts it. The checker measured the most elements the comprehension yields
    /// against the list's capacity, so no yield checks it, and the count, which never passes the capacity, carries no
    /// claim that it fits Int. Nothing reads the list while its loop runs: a value that reads the place it is written
    /// into is built in a copy of its own first, as <see cref="Aliases"/> finds by the names the checker resolved.
    /// </summary>
    public void Yield(HirYield yield)
    {
        var (list, count) = _collecting.Peek();
        Frame.Body.Store(yield.Value!, list.Type.Element, Element(list, new MirRead(count)));
        FillSlot(list, new MirRead(count));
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

    /// <summary>The slot <paramref name="at"/> of <paramref name="list"/> filled, which a write wrote.</summary>
    public void FillSlot(StoredList list, MirOperand at) => Frame.Builder.Emit(new MirMark(list.At, at, Filled: true));

    /// <summary>
    /// `mut xs with xs ++ [a, b];`: each element in turn written into the first empty slot of xs at that moment, which
    /// is checked to lie inside the capacity, so an append past the last empty slot raises there, and filled. The
    /// append holds its list, so no element changes its slots.
    /// </summary>
    public void Append(HirAppend append)
    {
        var list = List(append.Target);
        var root = State.Written(append);
        foreach (var element in append.Added.Elements)
        {
            var first = Frame.Temporary(State.Int, Position(list));
            var step = Step(list, first);
            Frame.Builder.Emit(new MirCheckBound(step, RaiseKind.WriteOutsideBounds, element.Span.Id) { Appends = true });
            stored.Written(element, list.Type.Element, list.At.Index(step), root);
            FillSlot(list, first);
        }
    }

    /// <summary>
    /// `mut xs with xs.clear();` empties every slot of the list at <paramref name="at"/>, and
    /// `mut xs with xs.clear(i);` slot i, once i is checked to lie inside the capacity, as a write of slot i is. The
    /// slots keep their bytes.
    /// </summary>
    public void Clear(HirCall clear, MirPlace at)
    {
        var list = Stored(at, (ListType)State.TypeOf(clear));
        if (clear.Arguments is not [var slot])
        {
            Frame.Builder.Emit(new MirOccupy(list.At, 0));
            return;
        }

        var index = Frame.Body.Translate(slot);
        Frame.Builder.Emit(new MirCheckBound(Step(list, index), RaiseKind.WriteOutsideBounds, clear.Span.Id));
        Frame.Builder.Emit(new MirMark(list.At, index, Filled: false));
    }

    /// <summary>The list <paramref name="place"/> names, an index's or a loop's.</summary>
    public StoredList List(HirExpression place) => Stored(stored.Place(place), (ListType)State.TypeOf(place));

    /// <summary>`xs.pos()`, the first empty slot of a list.</summary>
    public MirFirstEmpty Position(StoredList list) => new(list.At);

    /// <summary>`xs.len()`, the slots of a list, which its type knows.</summary>
    public MirConstant Slots(StoredList list) => Frame.Constant(list.Type.StoredCapacity, State.Int);

    /// <summary>
    /// A loop over the slots of <paramref name="list"/> that runs <paramref name="each"/> at each filled one, by its
    /// index, and passes over each empty one. Its bit is read as the slot is reached, so a slot the body fills before
    /// the loop reaches it is visited, and one it empties is not.
    /// </summary>
    public void Visit(HirSpan at, StoredList list, Action<MirOperand> each) =>
        _counting.Run(at, State.Int, Slots(list), index =>
        {
            var filled = Frame.Temporary(State.Bool, new MirFilled(list.At, index));
            var visit = Frame.Builder.NewBlock();
            var next = Frame.Builder.NewBlock();
            Frame.Builder.Seal(new MirBranch(Frame.Compared(filled, 0, negated: true), visit, next));
            Frame.Builder.Start(visit);
            each(index);
            Frame.Builder.Seal(new MirGoto(next));
            Frame.Builder.Start(next);
        });

    /// <summary>
    /// The loop variable of <paramref name="head"/>, and how each iteration binds it to the element at an index, which
    /// the loop keeps to a filled slot. A `mut for` names the element where it lies, as a match binding names its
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
    /// The slot of the element <paramref name="name"/> names where a `mut for` walks it, which a write fills, or null
    /// for any other name. A slot of a list the body keeps the shape of is filled already, so it is null there too.
    /// </summary>
    public (StoredList List, MirOperand At)? Walked(HirName name) => _walked.TryGetValue(State.Binding(name), out var slot) ? slot : null;

    private static StoredList Stored(MirPlace at, ListType type) => new(at, type);

    /// <summary>The step to the slot of <paramref name="list"/> that <paramref name="at"/>, a word or a constant, names.</summary>
    private MirIndex Step(StoredList list, MirOperand at) => new(at, Frame.Id(list.Type), Frame.Id(list.Type.Element));

    /// <summary>Where element <paramref name="at"/> of <paramref name="list"/> lies.</summary>
    private MirPlace Element(StoredList list, MirOperand at) => list.At.Index(Step(list, at));
}
