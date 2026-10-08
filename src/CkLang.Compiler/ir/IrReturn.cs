namespace CkLang.Compiler.Ir;

/// <summary>Return a scalar word, or nothing once a record or list result lies in the caller's destination.</summary>
public sealed record IrReturn(IrOperand? Value) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitReturn(this);
}
