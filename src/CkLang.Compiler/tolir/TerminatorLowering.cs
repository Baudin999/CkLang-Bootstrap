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

        var mask = lowering.Temporary();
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
    /// A write to standard output is the call into the crt's `ck_syscall` that makes Linux's write on stdout, of the
    /// count of bytes from the address. The call pushes its return address and nothing else past the frame,
    /// <see cref="IrTarget.SyscallBytes"/>, which the <see cref="IrTarget.CrtBytes"/> the stack reserves past the deepest
    /// frame cover.
    /// </summary>
    public IrTerminator VisitOutput(MirOutput output)
    {
        IReadOnlyList<IrOperand> words =
            [FunctionLowering.Constant(IrTarget.WriteCall), FunctionLowering.Constant(IrTarget.StandardOutput), lowering.Word(output.Address), lowering.Word(output.Count)];
        return new IrCall(IrTarget.SyscallSymbol, words, [], null, null, To(output.Return));
    }

    /// <summary>
    /// A call of the clock is the call into the crt's `ck_syscall` that makes Linux's clock_gettime of the monotonic
    /// clock into the time at its address, for `monotonic`, or Linux's clock_nanosleep on it until that time, for
    /// `sleepUntil`, with no remainder to write back. It takes <see cref="IrTarget.SyscallBytes"/> past the frame, as a
    /// write to standard output does.
    /// </summary>
    public IrTerminator VisitClock(MirClock clock)
    {
        var time = lowering.Word(clock.Time);
        var monotonic = FunctionLowering.Constant(IrTarget.MonotonicClock);
        IReadOnlyList<IrOperand> words = clock.Operation switch
        {
            FloorOperation.Monotonic => [FunctionLowering.Constant(IrTarget.ClockGetTimeCall), monotonic, time],
            FloorOperation.SleepUntil =>
                [FunctionLowering.Constant(IrTarget.ClockSleepCall), monotonic, FunctionLowering.Constant(IrTarget.AbsoluteTime), time, FunctionLowering.Constant(0)],
            _ => throw new InvalidOperationException($"compiler bug: `{clock.Operation}` is no call of the clock"),
        };
        return new IrCall(IrTarget.SyscallSymbol, words, [], null, null, To(clock.Return));
    }

    /// <summary>A stop reaches no LIR: <see cref="Pausing"/> lowers it into the stores and the return it is first.</summary>
    public IrTerminator VisitPause(MirPause pause) => throw new InvalidOperationException("compiler bug: a stop reached the lowering into LIR before the pausing pass");
}
