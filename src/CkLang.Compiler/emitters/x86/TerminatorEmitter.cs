using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits how each block ends. A function keeps no frame, so a return is its value in %rax and `ret`, and the return
/// address `call` pushes is the only thing a call puts on the stack.
/// </summary>
public sealed class TerminatorEmitter(EmitTarget target, Func<IrLabel, string> label)
    : IIrTerminatorVisitor
{
    public void VisitJump(IrJump jump) => target.Writer.Op(Jmp, label(jump.Target));

    /// <summary>The test compares and jumps on its own condition: no word holds its answer.</summary>
    public void VisitBranch(IrBranch branch)
    {
        var test = branch.Test;
        Comparisons.Compare(target, test.Left, test.Right);
        target.Writer.Op(Jump + Comparisons.Condition(test.Leaf), label(branch.WhenTrue));
        target.Writer.Op(Jmp, label(branch.WhenFalse));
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

        target.Writer.Op(Jmp, label(call.Continue));
    }
}
