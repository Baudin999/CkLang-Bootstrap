namespace CkLang.Compiler.Ir;

/// <summary>`target = left + right` on 64-bit signed integers. Overflow raises <see cref="IrRaiseKind.IntegerOverflow"/>.</summary>
public sealed record IrAdd(IrSlot Target, IrSlot Left, IrSlot Right) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitAdd(this);
}
