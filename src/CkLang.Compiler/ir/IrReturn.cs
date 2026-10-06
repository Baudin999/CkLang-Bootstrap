namespace CkLang.Compiler.Ir;

/// <summary>Return the scalar in a slot, or nothing once a record or list result lies in the caller's destination.</summary>
public sealed record IrReturn(IrSlot? Value) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitReturn(this);
}
