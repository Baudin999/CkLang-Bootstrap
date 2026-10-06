using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>Emits how each block ends. A function keeps no frame, so a return is its value in %rax and `ret`.</summary>
public sealed class TerminatorEmitter(AsmWriter writer, Addresses addresses, Func<IrLabel, string> label)
    : IIrTerminatorVisitor
{
    public void VisitJump(IrJump jump) => writer.Op(Jmp, label(jump.Target));

    public void VisitBranch(IrBranch branch)
    {
        writer.Op(Cmpq, AsmWriter.Immediate(0), addresses.Slot(branch.Condition));
        writer.Op(Jne, label(branch.WhenTrue));
        writer.Op(Jmp, label(branch.WhenFalse));
    }

    public void VisitReturn(IrReturn ret)
    {
        writer.Op(Mov, addresses.Slot(ret.Value), Rax);
        writer.Op(Ret);
    }

    public void VisitRaise(IrRaise raise) => writer.Op(Jmp, X86Emitter.RaiseSymbol(raise.Kind));
}
