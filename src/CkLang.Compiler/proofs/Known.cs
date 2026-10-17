namespace CkLang.Compiler.Proofs;

/// <summary>
/// What is known of the word a local holds at a point: the values it may hold, and the facts that bound them there, each
/// once, in the order they first bound it. A fact is its own sentence, as <see cref="ProofText"/> words it.
/// </summary>
public sealed record Known(Interval Range, IReadOnlyList<string> Reasons)
{
    /// <summary>What holds on either of two paths: every value either allows, bound by the facts of both.</summary>
    public Known Join(Known other) => new(Range.Hull(other.Range), Union(Reasons, other.Reasons));

    /// <summary>
    /// The values that also lie in <paramref name="bound"/>, which <paramref name="facts"/> prove; unchanged when the bound
    /// takes none away, so a fact that bounds nothing is not named.
    /// </summary>
    public Known Narrowed(Interval bound, IEnumerable<string> facts)
    {
        var range = Range.Meet(bound);
        return range == Range ? this : new(range, Union(Reasons, [.. facts]));
    }

    public bool Same(Known other) => Range == other.Range && Reasons.SequenceEqual(other.Reasons, StringComparer.Ordinal);

    private static IReadOnlyList<string> Union(IReadOnlyList<string> first, IReadOnlyList<string> second) =>
        [.. first.Concat(second).Distinct(StringComparer.Ordinal)];
}
