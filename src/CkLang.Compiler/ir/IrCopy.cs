namespace CkLang.Compiler.Ir;

/// <summary>`target = source`.</summary>
public sealed record IrCopy(IrSlot Target, IrSlot Source) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCopy(this);
}
