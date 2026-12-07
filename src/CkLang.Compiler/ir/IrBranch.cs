namespace CkLang.Compiler.Ir;

/// <summary>Continue at <see cref="WhenTrue"/> when the test holds, else at <see cref="WhenFalse"/>.</summary>
public sealed record IrBranch(IrCompare Test, IrDestination WhenTrue, IrDestination WhenFalse) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitBranch(this);
}
