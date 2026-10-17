using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Raises <see cref="Kind"/> unless <see cref="Index"/> lies below <see cref="Capacity"/>, the bound of a list. The index
/// is compared unsigned, so a negative one lies outside too. It changes nothing. <see cref="Claim"/> is the access whose
/// index it checks.
/// </summary>
public sealed record MirCheckBound(MirOperand Index, int Capacity, RaiseKind Kind, MirSource Claim) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCheckBound(this);
}
