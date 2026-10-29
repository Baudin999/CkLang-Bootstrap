using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Raises <see cref="RaiseKind.IntegerOverflow"/> unless the value lies from <see cref="Min"/> to <see cref="Max"/>,
/// which both lie inside the type of the value. <see cref="Claim"/> is the expression whose value it checks.
/// </summary>
public sealed record MirCheckFits(MirOperand Value, Int128 Min, Int128 Max, SourceId Claim) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCheckFits(this);
}
