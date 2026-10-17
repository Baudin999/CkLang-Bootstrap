namespace CkLang.Compiler.Ir;

/// <summary>Writes the low bits of a word into a place, as many as its format says.</summary>
public sealed record IrPut(IrPlace Target, IrOperand Value) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitPut(this);
}
