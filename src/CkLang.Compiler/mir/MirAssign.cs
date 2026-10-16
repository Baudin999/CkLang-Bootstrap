namespace CkLang.Compiler.Mir;

/// <summary>`target = value`: the local takes the value of the rvalue.</summary>
public sealed record MirAssign(MirLocal Target, MirRvalue Value) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitAssign(this);
}
