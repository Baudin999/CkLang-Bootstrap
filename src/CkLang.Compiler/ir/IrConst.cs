namespace CkLang.Compiler.Ir;

/// <summary>`target = value`.</summary>
public sealed record IrConst(IrSlot Target, long Value) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitConst(this);
}
