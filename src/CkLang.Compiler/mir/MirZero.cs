namespace CkLang.Compiler.Mir;

/// <summary>
/// Every slot of the list at <see cref="List"/> from slot <see cref="From"/> on set to zero, as a list's slots past what
/// its literal fills are.
/// </summary>
public sealed record MirZero(MirPlace List, int From) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitZero(this);
}
