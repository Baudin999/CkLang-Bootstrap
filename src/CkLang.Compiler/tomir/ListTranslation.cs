using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A list stored in bytes: its occupancy bits, one per slot, and its slots. Every slot inside the capacity may be read
/// or written, and a write fills it: its bit is set. A slot no one wrote holds zero, read as its type: a list literal
/// and a comprehension zero the slots past their elements, and a copy copies every slot, so no list holds what its
/// memory held before. An index reads one scalar element or writes one element, an append fills the first empty slots
/// or writes nothing, a concatenation keeps each item's slot, and a loop visits each filled slot. A slot is the index
/// step to it.
/// </summary>
public sealed class ListTranslation(IStoredTranslation stored)
{
    /// <summary>
    /// The list each comprehension being built writes and the word that counts what it yielded, the innermost on top,
    /// which its yields extend.
    /// </summary>
    private readonly Stack<(StoredList List, MirLocal Count)> _collecting = new();

    private readonly Counting _counting = new(stored.Frame);

    /// <summary>The field of the stdlib's `CollectionFull` that holds the free slots of the list an append writes.</summary>
    private const string FreeField = "free";

    /// <summary>The slot a comprehension writes its next element into.</summary>
    private const string CollectAt = "collect.at";

    /// <summary>The count of the filled slots of a list.</summary>
    private const string FilledCount = "filled.count";

    /// <summary>The slot a walk of a list's slots is at.</summary>
    private const string SlotAt = "slot.at";

    /// <summary>The field of the stdlib's `CollectionFull` that holds the filled items an append needed slots for.</summary>
    private const string NeededField = "needed";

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
            _collecting.Push((built, _counting.Counter(CollectAt, collect.Span, State.Int)));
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

    /// <summary>
    /// The list of <paramref name="from"/> at <paramref name="source"/> written at <paramref name="target"/> as a list of
    /// <paramref name="into"/>, of a bound at least its own, as the coercion at <paramref name="coercion"/> converts it.
    /// One of the same element is copied, which its lowering rebinds a run of bytes at a time. Else every slot starts
    /// empty and zeroed, and each filled slot's element is widened into the same slot there and fills it, in a loop over
    /// the slots of <paramref name="from"/>.
    /// </summary>
    public void Widened(ListType from, ListType into, MirPlace source, MirPlace target, HirSpan coercion)
    {
        if (from.Element == into.Element)
        {
            stored.Copy(source, target);
            return;
        }

        var narrow = Stored(source, from);
        var wide = Stored(target, into);
        Start(wide, 0);
        Visit(coercion, narrow, index =>
        {
            stored.Widened(from.Element, into.Element, Element(narrow, index), Element(wide, index), coercion);
            FillSlot(wide, index);
        });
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
        var option = State.DataOf((DataType)State.TypeOf(read));
        var holds = option.Variants.Single(variant => variant.HoldsOneValue);
        var none = option.Variants.Single(variant => !variant.HoldsOneValue);
        Reached(read, kept: false,
            element => stored.Copy(element, stored.Data.One(stored.Data.Tagged(at, holds), holds).At),
            () => stored.Data.Tagged(at, none));
    }

    /// <summary>
    /// `mut match xs[i]`: the slot <see cref="Reached"/> reaches, by i kept so an arm that writes it leaves the slot
    /// where it was. <paramref name="filled"/> is handed where the element lies and names it there, as a `mut for`
    /// names its element; no Option is built and no element is copied.
    /// </summary>
    public void Matched(HirIndex slot, Action<MirPlace> filled, Action empty) => Reached(slot, kept: true, filled, empty);

    /// <summary>
    /// The slot <paramref name="slot"/> names, its list worked out first and its index after, read into a temporary of
    /// its own when <paramref name="kept"/>, once the index is checked to lie inside the capacity: its bit runs
    /// <paramref name="filled"/>, handed where the element lies, or <paramref name="empty"/>, and both go on to one
    /// join. The one way a read of a slot reaches it.
    /// </summary>
    private void Reached(HirIndex slot, bool kept, Action<MirPlace> filled, Action empty)
    {
        var list = List(slot.Target);
        var index = Frame.Body.Translate(slot.Index);
        if (kept)
        {
            index = Frame.Kept(index);
        }

        var step = Step(list, index);
        Frame.Builder.Emit(new MirCheckBound(step, RaiseKind.ReadOutsideBounds, slot.Span.Id));
        var bit = Frame.Temporary(State.Bool, new MirFilled(list.At, index));
        var element = list.At.Index(step);
        Frame.Builder.Chain([bit], Branch, _ => filled(element), empty);
    }

    /// <summary>The branch on the occupancy bit <paramref name="bit"/>: to <paramref name="holds"/> when it is set, else to <paramref name="fails"/>.</summary>
    private void Branch(MirOperand bit, MirBlockId holds, MirBlockId fails) =>
        Frame.Builder.Seal(new MirBranch(Frame.Compared(bit, 0, negated: true), holds, fails));

    /// <summary>
    /// Where the element <paramref name="slot"/>, a slot a write names, lies in the list at <paramref name="list"/>, once
    /// its index, kept from the expressions after it on the <paramref name="write"/>'s path, is checked to lie inside the
    /// capacity; the slot joins the path.
    /// </summary>
    public MirPlace Slot(HirIndex slot, MirPlace list, WritePath write)
    {
        var holder = Stored(list, Typed(slot.Target));
        var at = Frame.Body.Before(write.Later, _ => Frame.Body.Translate(slot.Index));
        var step = Step(holder, at);
        Frame.Builder.Emit(new MirCheckBound(step, RaiseKind.WriteOutsideBounds, slot.Span.Id));
        write.Slots.Add((holder, at));
        return holder.At.Index(step);
    }

    /// <summary>The slot <paramref name="at"/> of <paramref name="list"/> filled, which a write wrote.</summary>
    public void FillSlot(StoredList list, MirOperand at) => Frame.Builder.Emit(new MirMark(list.At, at, Filled: true));

    /// <summary>
    /// `xs.clear()` and `xs.clear(i)`, written at <paramref name="at"/>: the list as it lies, copied, then every slot of
    /// the copy emptied, or slot i, once i is checked to lie inside the capacity, as a write of slot i is. The slots keep
    /// their bytes.
    /// </summary>
    public void Cleared(HirCall clear, MirPlace at)
    {
        var cleared = State.Listed(clear)!;
        stored.Copy(stored.Place(cleared.List), at);
        var list = Stored(at, Typed(clear));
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
    /// `a ++ b`, the call <paramref name="concat"/> of <paramref name="a"/> and <paramref name="b"/>, written at
    /// <paramref name="at"/>, a list of both capacities: every slot empty and zeroed, then each filled slot i of a
    /// written to slot i and filled, and each filled slot j of b to slot j past a's capacity. Each item keeps its slot,
    /// so an empty slot of a or b is an empty slot of the result. The capacity holds both, so no write checks its slot.
    /// </summary>
    public void Concatenated(HirCall concat, HirExpression a, HirExpression b, MirPlace at)
    {
        var first = List(a);
        var second = List(b);
        var list = Stored(at, Typed(concat));
        Start(list, 0);
        Visit(concat.Span, first, index =>
        {
            stored.Moved(first.Type.Element, Element(first, index), Element(list, index));
            FillSlot(list, index);
        });
        var past = Frame.Constant(first.Type.StoredCapacity, State.Int);
        Visit(concat.Span, second, index =>
        {
            var slot = Frame.Temporary(State.Int, new MirLeaf(FloorOperation.Add, State.Int.Format, [index, past], null));
            stored.Moved(second.Type.Element, Element(second, index), Element(list, slot));
            FillSlot(list, slot);
        });
    }

    /// <summary>
    /// `xs.append(ys)`, the call <paramref name="append"/>, on xs where it lies at <paramref name="place"/>, which a write
    /// of xs found, its indexes first; its answer, a value of `Unit or CollectionFull`, is written at
    /// <paramref name="at"/>. ys is worked out next, in a copy of its own when it reads <paramref name="root"/>, the local
    /// xs lies in, so the append reads it as it stood. Its filled items are counted, and the free slots of xs, its slots
    /// less its filled ones. When the items fit, each, in slot order, is written into the first empty slot of xs at that
    /// moment and fills it, <paramref name="fill"/> fills the slots on the path to xs, and the answer is Unit; no write
    /// can pass the capacity, so none is checked. When they do not fit, nothing is written, and the answer is
    /// `CollectionFull { free, needed }`.
    /// </summary>
    public void Appended(HirCall append, HirNode root, MirPlace place, MirPlace at, Action fill)
    {
        var call = State.Listed(append)!;
        var items = call.Items!;
        var list = Stored(place, Typed(call.List));
        var itemsType = Typed(items);
        var from = Stored(stored.Kept(items, itemsType, Aliases.Reads(State, items, root)), itemsType);
        var needed = Filled(append.Span, from);
        var filled = Filled(append.Span, list);
        var free = Frame.Temporary(State.Int, new MirLeaf(FloorOperation.Subtract, State.Int.Format, [Slots(list), filled], null));
        var answer = (UnionType)State.TypeOf(append);
        var fits = Frame.Builder.NewBlock();
        var full = Frame.Builder.NewBlock();
        var join = Frame.Builder.NewBlock();
        Frame.Builder.Seal(new MirBranch(new MirCompare(FloorOperation.SignedLessOrEqual, needed, free, null), fits, full));

        Frame.Builder.Start(fits);
        Visit(append.Span, from, index =>
        {
            var first = Frame.Temporary(State.Int, Position(list));
            stored.Moved(list.Type.Element, Element(from, index), Element(list, first));
            FillSlot(list, first);
        });
        fill();
        stored.Data.Sided(at, answer, State.Unit);
        Frame.Builder.Seal(new MirGoto(join));

        Frame.Builder.Start(full);
        var error = answer.Cases.OfType<RecordType>().Single();
        var payload = stored.Data.Sided(at, answer, error);
        stored.Put(State.Int, stored.Frame.Field(payload, error, FreeField).At, free);
        stored.Put(State.Int, stored.Frame.Field(payload, error, NeededField).At, needed);
        Frame.Builder.Seal(new MirGoto(join));

        Frame.Builder.Start(join);
    }

    /// <summary>The count of the filled slots of <paramref name="list"/>, which a loop over its slots, written at <paramref name="at"/>, counts.</summary>
    private MirOperand Filled(HirSpan at, StoredList list)
    {
        var count = _counting.Counter(FilledCount, at, State.Int);
        Visit(at, list, _ => Frame.Assign(count, new MirLeaf(FloorOperation.Add, State.Int.Format, [new MirRead(count), Frame.Constant(1, State.Int)], null)));
        return new MirRead(count);
    }

    /// <summary>The list <paramref name="place"/> names, an index's or a loop's.</summary>
    public StoredList List(HirExpression place) => Stored(stored.Place(place), Typed(place));

    /// <summary>The list type <paramref name="list"/> is laid out as: its own, or the one a newtype over a list is over.</summary>
    private ListType Typed(HirExpression list) => (ListType)DistinctType.Stored(State.TypeOf(list));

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
        _counting.Run(SlotAt, at, State.Int, Slots(list), index =>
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
