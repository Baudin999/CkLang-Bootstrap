using CkLang.Compiler.Ir;
using static CkLang.Compiler.ToLir.MachineCode;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Selects how each block ends. A return leaves the function as its <paramref name="frame"/> says, and a call passes
/// its words in <see cref="IrRegisters.WordArguments"/> and on the stack. A block that goes on to the block written
/// after it falls through to it with no jump. One selection ends one block, the block written before
/// <paramref name="next"/>.
/// </summary>
public sealed class TerminatorSelection(MachineCode code, SlotOperands operands, FrameSelection frame, IrLabel? next) : IIrTerminatorVisitor
{
    public void VisitJump(IrJump jump) => GoTo(jump.Target);

    /// <summary>
    /// The test compares and jumps on its own condition: no word holds its answer. When the true block comes next, the
    /// jump goes to the false block on the negated condition.
    /// </summary>
    public void VisitBranch(IrBranch branch)
    {
        var test = branch.Test;
        Comparisons.Compare(code, operands, test.Left, test.Right);
        if (Next(branch.WhenTrue))
        {
            code.JumpWhen(Comparisons.Negation(test.Operation), branch.WhenFalse);
            return;
        }

        code.JumpWhen(Comparisons.Condition(test.Operation), branch.WhenTrue);
        GoTo(branch.WhenFalse);
    }

    public void VisitReturn(IrReturn ret) => frame.Return(ret);

    /// <summary>
    /// A raise goes to the stub of its kind, once it writes its log on stderr when it has one: write(2, the log's
    /// bytes, their count), through the crt's `ck_syscall`, which reads them from %edi, %esi, %rdx and %rcx, on the stack
    /// aligned for that call as the stub aligns it, so the write takes no byte of the stack the stub's own call does
    /// not take.
    /// </summary>
    public void VisitRaise(IrRaise raise)
    {
        if (raise.Log is { } log)
        {
            code.Op(IrOpcode.And, Immediate(-IrTarget.StackAlignment), Quad(IrRegister.Rsp));
            code.Op(IrOpcode.Mov, Immediate(IrTarget.WriteCall), Named(IrRegister.Rdi, IrTarget.LongBits));
            code.Op(IrOpcode.Mov, Immediate(IrTarget.StandardError), Named(IrRegister.Rsi, IrTarget.LongBits));
            code.Op(IrOpcode.Lea, new IrMachineOperand.Log(log.Label), Quad(IrRegister.Rdx));
            code.Op(IrOpcode.Mov, Immediate(log.Bytes.Count), Quad(IrRegister.Rcx));
            code.Call(IrTarget.SyscallSymbol);
        }

        code.Jump(new IrDestination.Raise(raise.Kind));
    }

    /// <summary>
    /// Each word on the stack at its offset in the outgoing area, as an immediate or through %rax, then each word into
    /// its register, the call, the word it returns into the target or the float it returns into the float target when
    /// it has one, and on to the return block. The stack words go first, so the scratch they pass through holds no
    /// argument yet. The floats are in place already: LIR wrote them before the call, and nothing here touches a float
    /// register. A float result moves into its slot, a word, by the low 64 bits of <see cref="IrRegisters.FloatResult"/>,
    /// which hold an f32 or an f64 whole.
    /// </summary>
    public void VisitCall(IrCall call)
    {
        foreach (var passed in call.OnStack)
        {
            operands.Store(passed.Word, At(passed.Offset, IrRegister.Rsp));
        }

        foreach (var (argument, register) in call.InRegisters.Zip(FrameSelection.Arguments(call.InRegisters.Count)))
        {
            operands.Load(argument, register);
        }

        code.Call(call.Symbol);
        if (call.Target is { } result)
        {
            operands.Settle(IrRegisters.WordResult, result);
        }

        if (call.FloatTarget is { } number)
        {
            code.Op(IrOpcode.Movsd, Quad(IrRegisters.FloatResult), operands.Slot(number));
        }

        GoTo(call.Return);
    }

    /// <summary>A jump to <paramref name="destination"/>, unless it is the block written next.</summary>
    private void GoTo(IrDestination destination)
    {
        if (!Next(destination))
        {
            code.Jump(destination);
        }
    }

    private bool Next(IrDestination destination) => destination is IrDestination.Point point && point.Label == next;
}
