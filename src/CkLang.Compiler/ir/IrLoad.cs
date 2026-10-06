namespace CkLang.Compiler.Ir;

/// <summary>Reads the scalar at a place into a word, extending it to 64 bits as its kind says.</summary>
public sealed record IrLoad(IrSlot Target, IrPlace Source, IrScalar Kind) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitLoad(this);
}
