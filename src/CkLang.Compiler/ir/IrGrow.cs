namespace CkLang.Compiler.Ir;

/// <summary>The live length at <see cref="Length"/> becomes the larger of itself and <see cref="Index"/> plus one.</summary>
public sealed record IrGrow(IrOperand Index, IrPlace Length) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitGrow(this);
}
