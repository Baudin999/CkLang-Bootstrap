namespace CkLang.Compiler.Mir;

/// <summary>Continue at another block.</summary>
public sealed record MirGoto(MirBlockId Target) : MirTerminator
{
    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitGoto(this);
}
