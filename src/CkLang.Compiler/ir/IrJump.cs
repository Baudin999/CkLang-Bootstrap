namespace CkLang.Compiler.Ir;

/// <summary>Continue at <see cref="Target"/>.</summary>
public sealed record IrJump(IrDestination Target) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitJump(this);
}
