namespace CkLang.Compiler.Mir;

/// <summary>
/// The value at <see cref="To"/> made equal to the value at <see cref="From"/>, a list's slots past its live length
/// among them. Both are of one type, or <see cref="From"/> is a list that <see cref="To"/> holds every value of: a list
/// of the same element type with a bound at most its own, whose slots keep their values and whose slots past them are
/// empty. The two never overlap unless they are the same bytes.
/// </summary>
public sealed record MirCopy(MirPlace From, MirPlace To) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCopy(this);
}
