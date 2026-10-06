namespace CkLang.Compiler.Ir;

/// <summary>Writes the low bytes of a word into the scalar at a place.</summary>
public sealed record IrStore(IrPlace Target, IrSlot Source, IrScalar Kind) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitStore(this);
}
