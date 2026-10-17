namespace CkLang.Compiler.Ir;

/// <summary>Return a word to the caller, or none when null.</summary>
public sealed record IrReturn(IrOperand? Value) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitReturn(this);
}
