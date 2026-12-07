using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits how each block ends. A return leaves the function as its <paramref name="frame"/> says, and a call passes its
/// arguments as the <see cref="CallingConvention"/> says. A block that goes on to the block written after
/// it falls through to it with no jump, and a jump goes where <paramref name="threads"/> says it lands. One emitter ends
/// one block, the block written before <paramref name="next"/>.
/// </summary>
public sealed class TerminatorEmitter(EmitTarget target, Threads threads, Func<IrLabel, string> label, IrLabel? next, FunctionFrame frame)
    : IIrTerminatorVisitor
{
    public void VisitJump(IrJump jump) => GoTo(jump.Target);

    /// <summary>
    /// The test compares and jumps on its own condition: no word holds its answer. When the true block comes next, the
    /// jump goes to the false block on the negated condition.
    /// </summary>
    public void VisitBranch(IrBranch branch)
    {
        var test = branch.Test;
        Comparisons.Compare(target, test.Left, test.Right);
        if (Next(branch.WhenTrue))
        {
            target.Writer.Op(Jump + Comparisons.Negation(test.Operation), Destination(branch.WhenFalse));
            return;
        }

        target.Writer.Op(Jump + Comparisons.Condition(test.Operation), Destination(branch.WhenTrue));
        GoTo(branch.WhenFalse);
    }

    public void VisitReturn(IrReturn ret) => frame.Return(ret);

    /// <summary>
    /// A raise goes to the stub of its kind, once it writes its log on stderr when it has one: write(2, the log's
    /// bytes, their count), through the crt's `ck_syscall`, on the stack aligned for that call as the stub aligns it,
    /// so the write takes no byte of the stack the stub's own call does not take.
    /// </summary>
    public void VisitRaise(IrRaise raise)
    {
        if (raise.Log is { } log)
        {
            target.Writer.Op(And, AsmWriter.Immediate(StackAlignmentMask), Rsp);
            target.Writer.Op(Mov, AsmWriter.Immediate(IrTarget.WriteCall), Edi);
            target.Writer.Op(Mov, AsmWriter.Immediate(IrTarget.StandardError), Esi);
            target.Writer.Op(Lea, $"{label(log.Label)}({Rip})", Rdx);
            target.Writer.Op(Mov, AsmWriter.Immediate(log.Bytes.Count), Rcx);
            target.Writer.Op(Call, IrTarget.SyscallSymbol);
        }

        target.Writer.Op(Jmp, X86Emitter.RaiseSymbol(raise.Kind));
    }

    /// <summary>
    /// Each word on the stack at its offset in the outgoing area, as an immediate or through %rax, then each word into
    /// its register, the call, the word it returns into the target or the float it returns into the float target when
    /// it has one, and on to the return block. The stack words go first, so the scratch they pass through holds no
    /// argument yet. The floats are in place already: LIR wrote them before the call, and nothing here touches a float
    /// register. A float result moves into its slot, a word, by the low 64 bits of %xmm0, which hold an f32 or an f64
    /// whole.
    /// </summary>
    public void VisitCall(IrCall call)
    {
        foreach (var passed in call.OnStack)
        {
            target.Store(passed.Word, AsmWriter.Memory(passed.Offset, Rsp));
        }

        foreach (var (argument, register) in call.InRegisters.Zip(CallingConvention.Of(call.InRegisters.Count)))
        {
            target.Load(argument, register);
        }

        target.Writer.Op(Call, Quoted(call.Symbol));
        if (call.Target is { } result)
        {
            target.Settle(CallingConvention.Result, result);
        }

        if (call.FloatTarget is { } number)
        {
            target.Writer.Op(Movsd, FloatResult, target.Slot(number));
        }
        GoTo(call.Return);
    }

    /// <summary>A jump to <paramref name="block"/>, unless it lands on the block written next.</summary>
    private void GoTo(IrLabel block)
    {
        if (!Next(block))
        {
            target.Writer.Op(Jmp, Destination(block));
        }
    }

    private bool Next(IrLabel block) => threads.Lands(block) == next;

    private string Destination(IrLabel block) => threads.Destination(block, label);
}
