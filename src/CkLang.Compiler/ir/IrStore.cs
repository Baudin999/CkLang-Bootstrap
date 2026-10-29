namespace CkLang.Compiler.Ir;

/// <summary>Writes a word into a slot: another slot's word, or a constant.</summary>
public sealed record IrStore(IrSlot Target, IrOperand Value) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitStore(this);
}
