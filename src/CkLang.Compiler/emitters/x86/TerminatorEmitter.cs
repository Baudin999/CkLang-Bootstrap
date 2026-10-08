using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits how each block ends. A function keeps no frame, so a return is its value in %rax and `ret`, and the return
/// address `call` pushes is the only thing a call puts on the stack. A block that goes on to the block written after
/// it falls through to it with no jump.
/// </summary>
public sealed class TerminatorEmitter(EmitTarget target, Func<IrLabel, string> label)
    : IIrTerminatorVisitor
{
    private IrLabel? _next;

    /// <summary>Emits <paramref name="terminator"/>, the end of the block written before <paramref name="next"/>.</summary>
    public void Emit(IrTerminator terminator, IrLabel? next)
    {
        _next = next;
        terminator.Accept(this);
    }

    public void VisitJump(IrJump jump) => GoTo(jump.Target);

    /// <summary>
    /// The test compares and jumps on its own condition: no word holds its answer. When the true block comes next, the
    /// jump goes to the false block on the negated condition.
    /// </summary>
    public void VisitBranch(IrBranch branch)
    {
        var test = branch.Test;
        Comparisons.Compare(target, test.Left, test.Right);
        if (branch.WhenTrue == _next)
        {
            target.Writer.Op(Jump + Comparisons.Negation(test.Leaf), label(branch.WhenFalse));
            return;
        }

        target.Writer.Op(Jump + Comparisons.Condition(test.Leaf), label(branch.WhenTrue));
        GoTo(branch.WhenFalse);
    }

    public void VisitReturn(IrReturn ret)
    {
        if (ret.Value is { } value)
        {
            target.Load(value, Rax);
        }

        target.Writer.Op(Ret);
    }

    public void VisitRaise(IrRaise raise) => target.Writer.Op(Jmp, X86Emitter.RaiseSymbol(raise.Kind));

    public void VisitCall(IrCall call)
    {
        target.Writer.Op(Call, call.Callee);
        if (call.Result is { } result)
        {
            target.Writer.Op(Mov, Rax, target.Slot(result));
        }

        GoTo(call.Continue);
    }

    /// <summary>A jump to <paramref name="block"/>, unless it comes next.</summary>
    private void GoTo(IrLabel block)
    {
        if (block != _next)
        {
            target.Writer.Op(Jmp, label(block));
        }
    }
}
