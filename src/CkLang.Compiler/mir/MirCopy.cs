namespace CkLang.Compiler.Mir;

/// <summary>
/// The value at <see cref="To"/> made equal to the value at <see cref="From"/>, both of one type, a list's slots past
/// its live length among them. The two never overlap unless they are the same bytes.
/// </summary>
public sealed record MirCopy(MirPlace From, MirPlace To) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCopy(this);
}
