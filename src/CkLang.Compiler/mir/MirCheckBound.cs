using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Raises <see cref="Kind"/> unless the slot <see cref="Slot"/> names lies inside the capacity of the list it indexes,
/// which the step knows. The index is compared unsigned, so a negative one lies outside too. It changes nothing.
/// <see cref="Claim"/> is the access whose index it checks.
/// </summary>
public sealed record MirCheckBound(MirIndex Slot, RaiseKind Kind, MirSource Claim) : MirStatement
{
    /// <summary>
    /// For the check of an append, the elements it writes from the slot on, which must all lie inside the capacity;
    /// null for the check of an index. What `ckc flow` claims of it.
    /// </summary>
    public int? Appends { get; init; }

    /// <summary>The slots from the index on that must lie inside the capacity: an append's elements, or the one an index names.</summary>
    public int Slots => Appends ?? 1;

    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCheckBound(this);
}
