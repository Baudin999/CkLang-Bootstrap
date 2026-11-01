using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Raises <see cref="Kind"/> unless the slot <see cref="Slot"/> names lies inside the capacity of the list it indexes,
/// which the step knows. The index is compared unsigned, so a negative one lies outside too. It changes nothing.
/// <see cref="Claim"/> is the access whose index it checks.
/// </summary>
public sealed record MirCheckBound(MirIndex Slot, RaiseKind Kind, SourceId Claim) : MirStatement
{
    /// <summary>
    /// Whether it checks the slot an append writes an element into, the first empty one, which lies inside the capacity
    /// while one slot is empty; else it checks an index. What `ckc flow` claims of it.
    /// </summary>
    public bool Appends { get; init; }

    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCheckBound(this);
}
