namespace CkLang.Compiler.Ir;

/// <summary>Continue at <see cref="WhenTrue"/> when the test holds, else at <see cref="WhenFalse"/>.</summary>
public sealed record IrBranch(IrCompare Test, IrLabel WhenTrue, IrLabel WhenFalse) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitBranch(this);
}
