namespace CkLang.Compiler.Ir;

/// <summary>Continue at <see cref="WhenTrue"/> when the condition slot is nonzero, else at <see cref="WhenFalse"/>.</summary>
public sealed record IrBranch(IrSlot Condition, IrLabel WhenTrue, IrLabel WhenFalse) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitBranch(this);
}
