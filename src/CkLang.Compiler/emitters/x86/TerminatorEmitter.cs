using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits how each block ends. A return is its value in %rax, the <paramref name="reserved"/> bytes of the frame given
/// back, and `ret`. A block that goes on to the block written after
/// it falls through to it with no jump, and a jump goes where <paramref name="threads"/> says it lands. One emitter ends
/// one block, the block written before <paramref name="next"/>.
/// </summary>
public sealed class TerminatorEmitter(EmitTarget target, Threads threads, Func<IrLabel, string> label, IrLabel? next, int reserved)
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

    public void VisitReturn(IrReturn ret)
    {
        if (ret.Value is { } value)
        {
            target.Load(value, Rax);
        }

        target.Writer.Op(X86Names.Add, AsmWriter.Immediate(reserved), Rsp);
        target.Writer.Op(Ret);
    }

    public void VisitRaise(IrRaise raise) => target.Writer.Op(Jmp, X86Emitter.RaiseSymbol(raise.Kind));

    /// <summary>A jump to <paramref name="block"/>, unless it lands on the block written next.</summary>
    private void GoTo(IrLabel block)
    {
        if (!Next(block))
        {
            target.Writer.Op(Jmp, Destination(block));
        }
    }

    private bool Next(IrLabel block) => threads.Lands(block) == next;

    /// <summary>Where a jump to <paramref name="block"/> goes: the stub of the raise it lands on, or the block's label.</summary>
    private string Destination(IrLabel block) =>
        threads.Raises(block) is { } kind ? X86Emitter.RaiseSymbol(kind) : label(threads.Lands(block));
}
