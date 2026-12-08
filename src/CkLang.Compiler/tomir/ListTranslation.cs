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
/// slot, a concatenation keeps each item's slot, and a loop visits each filled slot. A slot is the index step to it.
/// </summary>
public sealed class ListTranslation(IStoredTranslation stored)
{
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

    /// <summary>
    /// `xs[i]`, written at <paramref name="at"/> as the Option it answers, once i is checked to lie inside the capacity:
    /// the slot's bit is read, and a filled slot is `Some` holding a copy of its element, an empty one `None`.
    /// </summary>
    public void Read(HirIndex read, MirPlace at)
    {
        var list = List(read.Target);
        var (index, step, filled) = Checked(list, read);
        var option = State.DataOf((DataType)State.TypeOf(read));
        var (some, none, join) = (Frame.Builder.NewBlock(), Frame.Builder.NewBlock(), Frame.Builder.NewBlock());
        Frame.Builder.Seal(new MirBranch(Frame.Compared(filled, 0, negated: true), some, none));
        Frame.Builder.Start(some);
        var holds = option.Variants.Single(variant => variant.HoldsOneValue);
        stored.Copy(list.At.Index(step), stored.Data.One(stored.Data.Tagged(at, holds), holds).At);

        Frame.Builder.Seal(new MirGoto(join));
        Frame.Builder.Start(none);
        stored.Data.Tagged(at, option.Variants.Single(variant => !variant.HoldsOneValue));
        Frame.Builder.Seal(new MirGoto(join));
        Frame.Builder.Start(join);
    }

    /// <summary>
    /// The index of <paramref name="read"/>, translated, its step into <paramref name="list"/> checked to lie inside the
    /// capacity, and the bit of that slot, read into a temporary: the steps a read of a slot starts with.
    /// </summary>
    private (MirOperand Index, MirIndex Step, MirOperand Filled) Checked(StoredList list, HirIndex read)
    {
        var index = Frame.Body.Translate(read.Index);
        var step = Step(list, index);
        Frame.Builder.Emit(new MirCheckBound(step, RaiseKind.ReadOutsideBounds, read.Span.Id));
        var filled = Frame.Temporary(State.Bool, new MirFilled(list.At, index));
        return (index, step, filled);
    }

    /// <summary>
    /// Where the element <paramref name="held"/>, the place its own write writes read in that write's value, lies in the
    /// list at <paramref name="list"/>: its index is checked to lie inside the capacity and its slot to be filled, and an
    /// empty slot raises, since the value reads what the slot holds.
    /// </summary>
    public MirPlace Held(HirIndex held, MirPlace list)
    {
        var holder = Stored(list, (ListType)State.TypeOf(held.Target));
        var (_, step, filled) = Checked(holder, held);
        var (reads, empty) = (Frame.Builder.NewBlock(), Frame.Builder.NewBlock());
        Frame.Builder.Seal(new MirBranch(Frame.Compared(filled, 0, negated: true), reads, empty));
        Frame.Builder.Start(empty);
        Frame.Builder.Seal(new MirRaise(RaiseKind.ReadEmptySlot, null));
        Frame.Builder.Start(reads);
        return holder.At.Index(step);
    }

    /// <summary>
    /// Where the element <paramref name="slot"/>, a slot a write names, lies in the list at <paramref name="list"/>, once
    /// its index, kept from the expressions after it on the <paramref name="write"/>'s path, is checked to lie inside the
    /// capacity; the slot joins the path.
    /// </summary>
    public MirPlace Slot(HirIndex slot, MirPlace list, WritePath write)
    {
        var holder = Stored(list, (ListType)State.TypeOf(slot.Target));
        var at = Frame.Body.Before(write.Later, _ => Frame.Body.Translate(slot.Index));
        var step = Step(holder, at);
        Frame.Builder.Emit(new MirCheckBound(step, RaiseKind.WriteOutsideBounds, slot.Span.Id));
        write.Slots.Add((holder, at));
        return holder.At.Index(step);
    }

    /// <summary>The slot <paramref name="at"/> of <paramref name="list"/> filled, which a write wrote.</summary>
    public void FillSlot(StoredList list, MirOperand at) => Frame.Builder.Emit(new MirMark(list.At, at, Filled: true));

    /// <summary>
    /// `mut xs with xs ++ [a, b];` for the list at <paramref name="at"/>: every element worked out first, left to right,
    /// as the list stood before the append, then each written in turn into the first empty slot at that moment, which is
    /// checked to lie inside the capacity, so an append past the last empty slot raises there, and filled. The append
    /// holds its list, so no element changes its slots.
    /// </summary>
    public void Append(HirAppend append, MirPlace at)
    {
        var list = Stored(at, (ListType)State.TypeOf(append.Target));
        var elements = append.Added.Elements;
        var worked = elements.Select((element, index) => Worked(element, list.Type.Element, elements.Skip(index + 1))).ToList();
        foreach (var (element, write) in elements.Zip(worked))
        {
            var first = Frame.Temporary(State.Int, Position(list));
            var step = Step(list, first);
            Frame.Builder.Emit(new MirCheckBound(step, RaiseKind.WriteOutsideBounds, element.Span.Id) { Appends = true });
            write(list.At.Index(step));
            FillSlot(list, first);
        }
    }

    /// <summary>
    /// <paramref name="element"/> of an append, a value of <paramref name="type"/>, worked out before the append writes
    /// a slot, and how it is written into one: a word into an operand that holds it, a value stored in bytes in a
    /// temporary of its own, or where it lies when it is a name or a field none of <paramref name="later"/> may write.
    /// </summary>
    private Action<MirPlace> Worked(HirExpression element, CkType type, IEnumerable<HirExpression> later)
    {
        if (type.Scalar)
        {
            var value = Frame.Body.Before(later, _ => Frame.Body.Converted(element, type));
            return slot => stored.Put(type, slot, value);
        }

        var from = stored.Kept(element, type, Frame.MayWrite(later));
        return slot => stored.Copy(from, slot);
    }

    /// <summary>
    /// `xs.clear()` and `xs.clear(i)`, written at <paramref name="at"/>: the list as it lies, copied, then every slot of
    /// the copy emptied, or slot i, once i is checked to lie inside the capacity, as a write of slot i is. The slots keep
    /// their bytes.
    /// </summary>
    public void Cleared(HirCall clear, MirPlace at)
    {
        var cleared = State.Listed(clear)!;
        stored.Copy(stored.Place(cleared.List), at);
        var list = Stored(at, (ListType)State.TypeOf(clear));
        if (cleared.Slot is not { } slot)
        {
            Frame.Builder.Emit(new MirOccupy(list.At, 0));
            return;
        }

        var index = Frame.Body.Translate(slot);
        Frame.Builder.Emit(new MirCheckBound(Step(list, index), RaiseKind.WriteOutsideBounds, clear.Span.Id));
        Frame.Builder.Emit(new MirMark(list.At, index, Filled: false));
    }

    /// <summary>
    /// `a ++ b`, written at <paramref name="at"/>, a list of both capacities: every slot empty and zeroed, then each
    /// filled slot i of a written to slot i and filled, and each filled slot j of b to slot j past a's capacity. Each
    /// item keeps its slot, so an empty slot of a or b is an empty slot of the result. The capacity holds both, so no
    /// write checks its slot.
    /// </summary>
    public void Concatenated(HirCall concat, MirPlace at)
    {
        var joined = State.Listed(concat)!;
        var first = List(joined.List);
        var second = List(joined.Items!);
        var list = Stored(at, (ListType)State.TypeOf(concat));
        Start(list, 0);
        Visit(concat.Span, first, index =>
        {
            Moved(first, index, Element(list, index));
            FillSlot(list, index);
        });
        var past = Frame.Constant(first.Type.StoredCapacity, State.Int);
        Visit(concat.Span, second, index =>
        {
            var slot = Frame.Temporary(State.Int, new MirLeaf(FloorOperation.Add, State.Int.Format, [index, past], null));
            Moved(second, index, Element(list, slot));
            FillSlot(list, slot);
        });
    }

    /// <summary>The element at <paramref name="index"/> of <paramref name="from"/> written at <paramref name="to"/>, a scalar through its word.</summary>
    private void Moved(StoredList from, MirOperand index, MirPlace to)
    {
        var type = from.Type.Element;
        if (!type.Scalar)
        {
            stored.Copy(Element(from, index), to);
            return;
        }

        var word = Frame.Temporary(type, stored.Loaded(type, Element(from, index)));
        stored.Put(type, to, word);
    }

    /// <summary>The list <paramref name="place"/> names, an index's or a loop's.</summary>
    public StoredList List(HirExpression place) => Stored(stored.Place(place), (ListType)State.TypeOf(place));

    /// <summary>`xs.pos()`, the first empty slot of a list.</summary>
    public MirFirstEmpty Position(StoredList list) => new(list.At);

    /// <summary>
    /// `Floor::stdout&lt;n&gt;(bytes)`: the bytes of the list before its first empty slot, written to standard output
    /// from where its first slot lies.
    /// </summary>
    public void Output(HirExpression bytes)
    {
        var list = List(bytes);
        var count = Frame.Temporary(State.Int, Position(list));
        var address = Frame.Address(Element(list, Frame.Constant(0, State.Int)));
        var written = Frame.Builder.NewBlock();
        Frame.Builder.Seal(new MirOutput(address, count, written));
        Frame.Builder.Start(written);
    }

    /// <summary>`xs.len()`, the slots of a list, which its type knows.</summary>
    public MirConstant Slots(StoredList list) => Frame.Constant(list.Type.StoredCapacity, State.Int);

    /// <summary>
    /// A loop over the slots of <paramref name="list"/> that runs <paramref name="each"/> at each filled one, by its
    /// index, and passes over each empty one. The checker refuses a write of the list in the loop's body other than
    /// through a `mut for`'s element, which keeps its slot filled, so each bit read as its slot is reached is the bit
    /// the list held when the loop started.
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
            return index => Frame.BindAt(variable, Element(list, index));
        }

        if (type.Scalar)
        {
            var word = Frame.Bind(variable, type);
            return index => Frame.Assign(word, stored.Loaded(type, Element(list, index)));
        }

        var local = Frame.BindAt(variable, Frame.StoredLocal(LocalName.Of(variable), type));
        return index => stored.Copy(Element(list, index), local);
    }

    private static StoredList Stored(MirPlace at, ListType type) => new(at, type);

    /// <summary>The step to the slot of <paramref name="list"/> that <paramref name="at"/>, a word or a constant, names.</summary>
    private MirIndex Step(StoredList list, MirOperand at) => new(at, Frame.Id(list.Type), Frame.Id(list.Type.Element));

    /// <summary>Where element <paramref name="at"/> of <paramref name="list"/> lies.</summary>
    private MirPlace Element(StoredList list, MirOperand at) => list.At.Index(Step(list, at));
}
