namespace CkLang.Compiler.Ir;

/// <summary>One method per terminator, so a new terminator is a compile error in every pass over LIR until it handles it.</summary>
public interface IIrTerminatorVisitor
{
    void VisitJump(IrJump jump);

    void VisitBranch(IrBranch branch);

    void VisitReturn(IrReturn ret);

    void VisitRaise(IrRaise raise);

    void VisitCall(IrCall call);

    void VisitSystemCall(IrSystemCall call);
}
