using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The Floor leaves of the kernel: each makes the syscall its declaration numbers on its values, and passes the
/// kernel's answer through, as the union its declaration names, the syscall's result or the kernel's error number. Each
/// value is passed as the checker proved the leaf's declaration says: a value in a word as it is; a record by its
/// address; a list of bytes or of records by its address and its count of filled slots, or, taken mut, of its first
/// empty slot and its count of free slots, whose answer is the count of slots the kernel wrote there, which the leaf
/// fills; and a path by the address of a copy of its bytes ended by a 0 byte. The compiler computes every count and
/// every size.
/// </summary>
public sealed class KernelTranslation(IStoredTranslation stored, ListTranslation lists)
{
    /// <summary>The slot past the first empty one of the list a leaf of the kernel writes, which the leaf fills.</summary>
    private const string FilledAt = "kernel.at";

    /// <summary>The byte of a path the kernel reads, which the copy of its bytes takes.</summary>
    private const string PathAt = "kernel.path";

    private readonly Counting _counting = new(stored.Frame);

    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;
    private MirFunctionBuilder Builder => stored.Frame.Builder;

    /// <summary>
    /// <paramref name="call"/>, the call of <paramref name="kernel"/>, made, and the union it answers written at
    /// <paramref name="at"/>: its result side on the syscall's return, the slots it wrote filled, or its error side,
    /// the error number in its one field, on a failure.
    /// </summary>
    public void Into(HirCall call, KernelCall kernel, MirPlace at)
    {
        var leaf = kernel.Leaf;
        var operands = new List<MirOperand>();
        Written? written = null;
        for (var index = 0; index < kernel.Arguments.Count; index++)
        {
            var argument = kernel.Arguments[index];
            switch (leaf.Passes[index])
            {
                case KernelPassing.Word:
                    operands.Add(Frame.Body.Translate(argument));
                    break;
                case KernelPassing.Place:
                case KernelPassing.Written:
                    operands.Add(Frame.Address(stored.Located(argument, State.TypeOf(argument))));
                    break;
                case KernelPassing.Filled:
                    Filled(lists.List(argument), operands);
                    break;
                case KernelPassing.Free:
                    written = Free(lists.List(argument), operands);
                    break;
                case KernelPassing.Terminated:
                    operands.Add(Terminated(call.Span, lists.List(argument)));
                    break;
            }
        }

        var answer = Frame.NewLocal(null, State.Int);
        var answered = Builder.NewBlock();
        var failed = Builder.NewBlock();
        var join = Builder.NewBlock();
        Builder.Seal(new MirSystemCall(leaf.Number, operands, answer, answered, failed) { WritesMemory = leaf.WritesMemory });

        var union = (UnionType)State.TypeOf(call);
        Builder.Start(answered);
        if (written is { } list)
        {
            Fill(call.Span, list, new MirRead(answer));
        }

        var payload = stored.Data.Sided(at, union, leaf.Result);
        if (leaf.Result is not UnitType)
        {
            stored.Put(leaf.Result, payload, new MirRead(answer));
        }

        Builder.Seal(new MirGoto(join));

        Builder.Start(failed);
        var number = State.RecordOf(leaf.Error).Fields[0];
        var field = stored.Data.Sided(at, union, leaf.Error).Field(0, Frame.Id(number.Type));
        stored.Put(number.Type, field, new MirRead(answer));
        Builder.Seal(new MirGoto(join));

        Builder.Start(join);
    }

    /// <summary>A list the kernel writes from <see cref="From"/>, its first empty slot when the call is made.</summary>
    private sealed record Written(StoredList List, MirOperand From);

    /// <summary><paramref name="list"/> passed for the kernel to read: the address of its first slot, and the count of its filled ones.</summary>
    private void Filled(StoredList list, List<MirOperand> operands)
    {
        operands.Add(Frame.Address(lists.Element(list, Frame.Constant(0, State.Int))));
        operands.Add(Frame.Temporary(State.Int, lists.Position(list)));
    }

    /// <summary>
    /// <paramref name="list"/> passed for the kernel to write: the address of its first empty slot, and the count of
    /// its free ones, its slots past the filled ones.
    /// </summary>
    private Written Free(StoredList list, List<MirOperand> operands)
    {
        var from = Frame.Temporary(State.Int, lists.Position(list));
        var free = Frame.Temporary(State.Int, new MirLeaf(FloorOperation.Subtract, State.Int.Format, [lists.Slots(list), from], null));
        operands.Add(Frame.Address(lists.Element(list, from)));
        operands.Add(free);
        return new Written(list, from);
    }

    /// <summary>
    /// The address of a copy of the bytes of <paramref name="path"/> ended by a 0 byte, as the kernel reads a path: a
    /// list of one slot more than the path has, its filled bytes copied into its first slots and a 0 after them.
    /// </summary>
    private MirOperand Terminated(HirSpan at, StoredList path)
    {
        var element = path.Type.Element;
        var type = new ListType(element, new ValueArgument(path.Type.StoredCapacity + 1));
        var copy = new StoredList(Frame.StoredLocal(null, type), type);
        var count = Frame.Temporary(State.Int, lists.Position(path));
        _counting.Run(PathAt, at, State.Int, count, slot =>
        {
            var letter = Frame.Temporary(element, stored.Loaded(element, lists.Element(path, slot)));
            stored.Put(element, lists.Element(copy, slot), letter);
        });
        stored.Put(element, lists.Element(copy, count), Frame.Constant(0, element));
        return Frame.Address(lists.Element(copy, Frame.Constant(0, State.Int)));
    }

    /// <summary>The <paramref name="count"/> slots of <paramref name="written"/> the kernel wrote, from its first empty one on, filled.</summary>
    private void Fill(HirSpan at, Written written, MirOperand count) =>
        _counting.Run(FilledAt, at, State.Int, count, slot =>
        {
            var past = Frame.Temporary(State.Int, new MirLeaf(FloorOperation.Add, State.Int.Format, [written.From, slot], null));
            lists.FillSlot(written.List, past);
        });
}
