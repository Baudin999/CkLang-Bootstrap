namespace CkLang.Compiler.Ir;

/// <summary>Continue at another block.</summary>
public sealed record IrJump(IrLabel Target) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitJump(this);
}
