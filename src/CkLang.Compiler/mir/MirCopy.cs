namespace CkLang.Compiler.Mir;

/// <summary>
/// The <see cref="Size"/> bytes at <see cref="From"/> copied to <see cref="To"/> as they lie: a value of a fixed layout,
/// as a record is, whatever its fields hold. The two never overlap unless they are the same bytes.
/// </summary>
public sealed record MirCopy(MirLocation From, MirLocation To, int Size) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCopy(this);
}
