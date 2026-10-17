namespace CkLang.Compiler.Mir;

/// <summary><see cref="Size"/> bytes at <see cref="To"/> set to zero, as a list's slots past what its literal fills are.</summary>
public sealed record MirZero(MirLocation To, int Size) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitZero(this);
}
