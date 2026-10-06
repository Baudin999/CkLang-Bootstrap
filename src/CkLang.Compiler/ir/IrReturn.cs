namespace CkLang.Compiler.Ir;

/// <summary>Return the value in a slot.</summary>
public sealed record IrReturn(IrSlot Value) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitReturn(this);
}
