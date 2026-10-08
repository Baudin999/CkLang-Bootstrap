namespace CkLang.Compiler.Ir;

/// <summary>
/// Writes the low bytes of a word into the scalar at a place: a slot's word, or a constant such as a literal's length
/// or one of its bytes.
/// </summary>
public sealed record IrStore(IrPlace Target, IrOperand Source, IrScalar Kind) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitStore(this);
}
