namespace CkLang.Compiler.Ir;

/// <summary>Raise a run-time error. Nothing traps it in this slice, so the process exits.</summary>
public sealed record IrRaise(IrRaiseKind Kind) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitRaise(this);
}
