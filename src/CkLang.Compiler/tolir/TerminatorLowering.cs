using System.Text;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The terminator of <paramref name="block"/> as its LIR terminator, its operands lowered by <paramref
/// name="lowering"/>. Block i is the label `block{i}`, a branch compares as its test does, a return that ends block i
/// begins at the code point `return{i}`, a raise that ends block i logs the bytes labelled `log{i}`, and a call names
/// its callee by the symbol of its function, function i taking <c>symbols[i]</c>. The floats a terminator reads take
/// the SSE instructions <paramref name="floats"/> selects, before it.
/// </summary>
public sealed class TerminatorLowering(FunctionLowering lowering, FloatSelection floats, IReadOnlyList<string> symbols, MirBlockId block)
    : IMirTerminatorVisitor<IrTerminator>
{
    private const string BlockStem = "block";
    private const string ReturnStem = "return";
    private const string LogStem = "log";
    private const string LineBreak = "\n";

    /// <summary>The type of the word a comparison of floats writes its mask into: its bits, as a u64.</summary>
    private const string Mask = "u64";

    public static IrLabel Label(MirBlockId id) => new($"{BlockStem}{id.Index}");

    /// <summary>A jump to block <paramref name="id"/>.</summary>
    public static IrDestination To(MirBlockId id) => new IrDestination.Point(Label(id));

    public IrTerminator VisitGoto(MirGoto jump) => new IrJump(To(jump.Target));

    /// <summary>
    /// A branch compares as its test does. A comparison of floats writes its mask into a word slot of its own first,
    /// and the branch tests the mask against 0.
    /// </summary>
    public IrTerminator VisitBranch(MirBranch branch)
    {
        var test = branch.Test;
        if (!FloorOperations.Floats(test.Operation))
        {
            return new IrBranch(new IrCompare(test.Operation, lowering.Word(test.Left), lowering.Word(test.Right)), To(branch.Then), To(branch.Else));
        }

        var mask = lowering.Temporary(Mask);
        floats.Compare(test.Operation, test.Left, test.Right, mask);
        return new IrBranch(new IrCompare(FloorOperation.NotEqual, new IrOperand.InSlot(mask), FunctionLowering.Constant(0)), To(branch.Then), To(branch.Else));
    }

    /// <summary>A return gives its caller a word in %rax, or a float, which it writes into %xmm0 first.</summary>
    public IrTerminator VisitReturn(MirReturn ret)
    {
        var point = new IrLabel($"{ReturnStem}{block.Index}");
        if (ret.Value is { } value && lowering.Float(value) is { } format)
        {
            floats.Return(format, value);
            return new IrReturn(null, point);
        }

        return new IrReturn(ret.Value is { } word ? lowering.Word(word) : null, point);
    }

    /// <summary>A raise, with the line it logs as the bytes it writes: the line, as UTF-8, and its line break.</summary>
    public IrTerminator VisitRaise(MirRaise raise)
    {
        if (raise.Log is not { } line)
        {
            return new IrRaise(raise.Kind, null);
        }

        var bytes = Encoding.UTF8.GetBytes(line + LineBreak);
        return new IrRaise(raise.Kind, new IrLog(new IrLabel($"{LogStem}{block.Index}"), bytes));
    }

    /// <summary>
    /// A call passes its values as <see cref="CallWords"/> says: its floats written where they travel before it, and
    /// its words in the argument registers and on the stack. A float it returns goes into a float destination.
    /// </summary>
    public IrTerminator VisitCall(MirCall call)
    {
        var placed = lowering.Call(call.Arguments);
        IReadOnlyList<IrOperand> words = [.. placed.InRegisters.Select(lowering.Word)];
        IReadOnlyList<IrPassed> stacked = [.. placed.OnStack.Where(passed => lowering.Float(passed.Value) is null).Select(passed => new IrPassed(lowering.Word(passed.Value), passed.Offset))];
        floats.Pass(placed);
        var destination = call.Destination is { } local ? FunctionLowering.Slot(local) : (IrSlot?)null;
        var returnsFloat = destination is { } slot && lowering.Float(slot) is not null;
        return new IrCall(symbols[call.Callee.Index], words, stacked, returnsFloat ? null : destination, returnsFloat ? destination : null, To(call.Return));
    }

    /// <summary>
    /// A call of the kernel is the call into the crt's `ck_syscall` with the call's number and its arguments. The call
    /// pushes its return address and nothing else past the frame, <see cref="IrTarget.SyscallBytes"/>, which the
    /// <see cref="IrTarget.CrtBytes"/> the stack reserves past the deepest frame cover. Each failure it names is the
    /// answer Linux spells it by, its error number negated.
    /// </summary>
    public IrTerminator VisitSystemCall(MirSystemCall call)
    {
        var operands = call.Operands.Select(lowering.Word).ToList();
        IrSlot? destination = null;
        if (call.Destination is { } local)
        {
            destination = FunctionLowering.Slot(local);
        }

        IReadOnlyList<IrFailure> failures = [.. call.Failures.Select(failure => new IrFailure(-ErrorNumber(failure.Error), To(failure.To)))];
        IrDestination? failed = null;
        if (call.Failed is { } block)
        {
            failed = To(block);
        }

        return new IrSystemCall(Words(call.Call, operands), destination, failures, failed, To(call.Return));
    }

    /// <summary>
    /// The words `ck_syscall` takes for <paramref name="call"/>: Linux's write on stdout of the count of bytes from the
    /// address; Linux's read from stdin of at most the count of bytes into the address; clock_gettime of the monotonic
    /// clock into the time at the address; clock_nanosleep on the monotonic clock until the time at the address, with no
    /// remainder to write back; open with the flags and the permissions of what it opens for; pread64 from the file's
    /// start; write; lseek to the file's end, which answers its bytes, or to a directory's first entry; close; getdents64;
    /// unlink, mkdir and rmdir; epoll_create1; epoll_ctl adding a file; and epoll_wait for one event.
    /// </summary>
    private static IReadOnlyList<IrOperand> Words(SystemCall call, IReadOnlyList<IrOperand> operands)
    {
        var monotonic = FunctionLowering.Constant(IrTarget.MonotonicClock);
        return call switch
        {
            SystemCall.WriteStandardOutput =>
                [FunctionLowering.Constant(IrTarget.WriteCall), FunctionLowering.Constant(IrTarget.StandardOutput), operands[0], operands[1]],
            SystemCall.ReadStandardInput =>
                [FunctionLowering.Constant(IrTarget.ReadCall), FunctionLowering.Constant(IrTarget.StandardInput), operands[0], operands[1]],
            SystemCall.ReadClock => [FunctionLowering.Constant(IrTarget.ClockGetTimeCall), monotonic, operands[0]],
            SystemCall.SleepUntil =>
                [FunctionLowering.Constant(IrTarget.ClockSleepCall), monotonic, FunctionLowering.Constant(IrTarget.AbsoluteTime), operands[0], FunctionLowering.Constant(0)],
            SystemCall.OpenToRead => Open(operands[0], IrTarget.OpenReadOnly),
            SystemCall.OpenToWrite => Open(operands[0], IrTarget.OpenWriteOnly | IrTarget.OpenCreate | IrTarget.OpenTruncate),
            SystemCall.OpenToAppend => Open(operands[0], IrTarget.OpenWriteOnly | IrTarget.OpenCreate | IrTarget.OpenAppend),
            SystemCall.ReadFromStart => [FunctionLowering.Constant(IrTarget.ReadAtCall), operands[0], operands[1], operands[2], FunctionLowering.Constant(0)],
            SystemCall.WriteBytes => [FunctionLowering.Constant(IrTarget.WriteCall), operands[0], operands[1], operands[2]],
            SystemCall.MeasureFile => [FunctionLowering.Constant(IrTarget.SeekCall), operands[0], FunctionLowering.Constant(0), FunctionLowering.Constant(IrTarget.SeekFromEnd)],
            SystemCall.Close => [FunctionLowering.Constant(IrTarget.CloseCall), operands[0]],
            SystemCall.OpenDirectory => Open(operands[0], IrTarget.OpenReadOnly | IrTarget.OpenDirectory),
            SystemCall.ReadEntries => [FunctionLowering.Constant(IrTarget.EntriesCall), operands[0], operands[1], operands[2]],
            SystemCall.RewindDirectory => [FunctionLowering.Constant(IrTarget.SeekCall), operands[0], FunctionLowering.Constant(0), FunctionLowering.Constant(IrTarget.SeekFromStart)],
            SystemCall.MakeDirectory => [FunctionLowering.Constant(IrTarget.MakeDirectoryCall), operands[0], FunctionLowering.Constant(IrTarget.DirectoryMode)],
            SystemCall.RemoveDirectory => [FunctionLowering.Constant(IrTarget.RemoveDirectoryCall), operands[0]],
            SystemCall.RemoveFile => [FunctionLowering.Constant(IrTarget.UnlinkCall), operands[0]],
            SystemCall.EpollCreate => [FunctionLowering.Constant(IrTarget.EpollCreateCall), operands[0]],
            SystemCall.EpollWatch => [FunctionLowering.Constant(IrTarget.EpollControlCall), operands[0], FunctionLowering.Constant(IrTarget.EpollAdd), operands[1], operands[2]],
            SystemCall.EpollWait => [FunctionLowering.Constant(IrTarget.EpollWaitCall), operands[0], operands[1], FunctionLowering.Constant(IrTarget.EpollEvents), operands[2]],
            _ => throw new InvalidOperationException($"compiler bug: `{call}` is no call of the kernel"),
        };
    }

    /// <summary>The words of Linux's open of the path at <paramref name="path"/> with <paramref name="flags"/>, closed on exec, and the permissions of a file it creates.</summary>
    private static IReadOnlyList<IrOperand> Open(IrOperand path, int flags) =>
        [FunctionLowering.Constant(IrTarget.OpenCall), path, FunctionLowering.Constant(flags | IrTarget.OpenCloseOnExec), FunctionLowering.Constant(IrTarget.FileMode)];

    /// <summary>The number Linux spells <paramref name="error"/> by.</summary>
    private static int ErrorNumber(KernelError error) => error switch
    {
        KernelError.NoEntry => IrTarget.NoEntryError,
        KernelError.NotDirectory => IrTarget.NotDirectoryError,
        KernelError.IsDirectory => IrTarget.IsDirectoryError,
        KernelError.Denied => IrTarget.DeniedError,
        KernelError.NotPermitted => IrTarget.NotPermittedError,
        KernelError.ReadOnly => IrTarget.ReadOnlyError,
        KernelError.Busy => IrTarget.BusyError,
        KernelError.Exists => IrTarget.ExistsError,
        KernelError.NotEmpty => IrTarget.NotEmptyError,
        _ => throw new InvalidOperationException($"compiler bug: `{error}` is no failure of the kernel"),
    };

    /// <summary>A stop reaches no LIR: <see cref="Pausing"/> lowers it into the stores and the return it is first.</summary>
    public IrTerminator VisitPause(MirPause pause) => throw new InvalidOperationException("compiler bug: a stop reached the lowering into LIR before the pausing pass");
}
