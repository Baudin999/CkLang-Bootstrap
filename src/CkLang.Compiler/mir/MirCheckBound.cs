using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Raises <see cref="Kind"/> unless <see cref="Index"/> lies below <see cref="Capacity"/>, the bound of a list. The index
/// is compared unsigned, so a negative one lies outside too. It changes nothing. <see cref="Claim"/> is the access whose
/// index it checks.
/// </summary>
public sealed record MirCheckBound(MirOperand Index, int Capacity, RaiseKind Kind, MirSource Claim) : MirStatement
{
    /// <summary>
    /// For the check of an append, the elements it adds and the list's capacity, which <see cref="Capacity"/> leaves room
    /// for past the live length the index holds; null for the check of an index. What `ckc flow` claims of it.
    /// </summary>
    public (int Count, int Capacity)? Appends { get; init; }

    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCheckBound(this);
}
