namespace CkLang.Compiler.Ir;

/// <summary>The live length at <see cref="Length"/> set to <see cref="From"/> plus <see cref="Count"/>.</summary>
public sealed record IrExtend(IrOperand From, int Count, IrPlace Length) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitExtend(this);
}
