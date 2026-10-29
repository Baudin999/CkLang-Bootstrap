namespace CkLang.Compiler.Proofs;

/// <summary>
/// What is known of the value a local holds at a point: the values it may hold, and apart from them the reasons that
/// bound each end, each once, in the order they first bound it. An end at an end of <see cref="Interval.Any"/> needs no
/// reason. Only <see cref="Range"/> decides a proof and the walk's fixed point; the reasons only name it.
/// </summary>
public sealed record Known
{
    public Known(Interval range, IReadOnlyList<Reason> lowBy, IReadOnlyList<Reason> highBy)
    {
        Range = range;
        LowBy = range.Lo <= Interval.Any.Lo ? [] : lowBy;
        HighBy = range.Hi >= Interval.Any.Hi ? [] : highBy;
    }

    public Interval Range { get; }

    public IReadOnlyList<Reason> LowBy { get; }

    public IReadOnlyList<Reason> HighBy { get; }

    /// <summary>The values of <paramref name="range"/>, both ends bound by <paramref name="by"/>.</summary>
    public static Known Of(Interval range, IReadOnlyList<Reason> by) => new(range, by, by);

    /// <summary>Every reason that bounds either end.</summary>
    public IReadOnlyList<Reason> By => Union(LowBy, HighBy);

    /// <summary>What holds on either of two paths: every value either allows, each end bound by the reasons of both.</summary>
    public Known Join(Known other) =>
        Range.Empty ? other : other.Range.Empty ? this : new(Range.Hull(other.Range), Union(LowBy, other.LowBy), Union(HighBy, other.HighBy));

    /// <summary>
    /// The values that also lie in <paramref name="bound"/>: each end it moves takes the bound's reasons, and an end it
    /// leaves keeps its own, so a reason that bounds nothing is not named.
    /// </summary>
    public Known Meet(Known bound)
    {
        var (low, lowBy) = bound.Range.Lo > Range.Lo ? (bound.Range.Lo, bound.LowBy) : (Range.Lo, LowBy);
        var (high, highBy) = bound.Range.Hi < Range.Hi ? (bound.Range.Hi, bound.HighBy) : (Range.Hi, HighBy);
        return new(new(low, high), lowBy, highBy);
    }

    /// <summary>
    /// These values once a loop came back to them as <paramref name="then"/> and they still grow: each end that moved
    /// goes to <paramref name="declared"/>'s end and its reasons, and past that to the end of <see cref="Interval.Any"/>.
    /// </summary>
    public Known Widened(Known then, Known declared)
    {
        var (low, lowBy) = Range.Lo >= then.Range.Lo ? (Range.Lo, LowBy)
            : Range.Lo >= declared.Range.Lo ? (declared.Range.Lo, declared.LowBy)
            : (Interval.Any.Lo, []);
        var (high, highBy) = Range.Hi <= then.Range.Hi ? (Range.Hi, HighBy)
            : Range.Hi <= declared.Range.Hi ? (declared.Range.Hi, declared.HighBy)
            : (Interval.Any.Hi, []);
        return new(new(low, high), lowBy, highBy);
    }

    public static IReadOnlyList<Reason> Union(IReadOnlyList<Reason> first, IReadOnlyList<Reason> second) => [.. first.Concat(second).Distinct()];
}
