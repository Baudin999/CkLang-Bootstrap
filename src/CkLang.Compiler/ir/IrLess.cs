namespace CkLang.Compiler.Ir;

/// <summary>`target = left &lt; right` on 64-bit signed integers, as 1 or 0.</summary>
public sealed record IrLess(IrSlot Target, IrSlot Left, IrSlot Right) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitLess(this);
}
