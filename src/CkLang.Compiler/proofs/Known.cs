namespace CkLang.Compiler.Proofs;

/// <summary>
/// What is known of the value a local holds at a point: the values it may hold, and apart from them the reasons that
/// bound each end, and the reasons that leave 0 out from between them, each once, in the order they first bound it. An
/// end at an end of <see cref="Interval.Any"/> needs no reason. Only <see cref="Range"/> decides a proof and the walk's
/// fixed point; the reasons only name it.
/// </summary>
public sealed record Known
{
    public Known(Interval range, IReadOnlyList<Reason> lowBy, IReadOnlyList<Reason> highBy, IReadOnlyList<Reason> zeroBy)
    {
        Range = range;
        LowBy = range.Lo <= Interval.Any.Lo ? [] : lowBy;
        HighBy = range.Hi >= Interval.Any.Hi ? [] : highBy;
        ZeroBy = range.NoZero ? zeroBy : [];
    }

    public Interval Range { get; }

    public IReadOnlyList<Reason> LowBy { get; }

    public IReadOnlyList<Reason> HighBy { get; }

    /// <summary>The reasons 0 is not among the values that lie between the ends, when it is not.</summary>
    public IReadOnlyList<Reason> ZeroBy { get; }

    /// <summary>The values of <paramref name="range"/>, both ends and any 0 left out bound by <paramref name="by"/>.</summary>
    public static Known Of(Interval range, IReadOnlyList<Reason> by) => new(range, by, by, by);

    /// <summary>Every reason that bounds the values.</summary>
    public IReadOnlyList<Reason> By => Union(Union(LowBy, HighBy), ZeroBy);

    /// <summary>What holds on either of two paths: every value either allows, each end and a 0 left out bound by the reasons of both.</summary>
    public Known Join(Known other) =>
        Range.Empty ? other
        : other.Range.Empty ? this
        : new(Range.Hull(other.Range), Union(LowBy, other.LowBy), Union(HighBy, other.HighBy), Union(Excluding, other.Excluding));

    /// <summary>
    /// The values that also lie in <paramref name="bound"/>: each end it moves takes the bound's reasons, and an end it
    /// leaves keeps its own, so a reason that bounds nothing is not named. A 0 either leaves out stays out, for the
    /// reasons of the one that left it out first, and an end at 0 moves past it for those reasons too.
    /// </summary>
    public Known Meet(Known bound)
    {
        var (low, lowBy) = bound.Range.Lo > Range.Lo ? (bound.Range.Lo, bound.LowBy) : (Range.Lo, LowBy);
        var (high, highBy) = bound.Range.Hi < Range.Hi ? (bound.Range.Hi, bound.HighBy) : (Range.Hi, HighBy);
        var met = Range.Meet(bound.Range);
        var zeroBy = Range.NoZero ? ZeroBy : bound.ZeroBy;
        return new(met, met.Lo == low ? lowBy : Union(lowBy, zeroBy), met.Hi == high ? highBy : Union(highBy, zeroBy), zeroBy);
    }

    /// <summary>
    /// These values once a loop came back to them as <paramref name="then"/> and they still grow: each end that moved
    /// goes to <paramref name="declared"/>'s end and its reasons, and past that to the end of <see cref="Interval.Any"/>.
    /// Values whose ends did not move stay as they are; once an end moves, a 0 left out is let in again.
    /// </summary>
    public Known Widened(Known then, Known declared)
    {
        if (Range.Lo >= then.Range.Lo && Range.Hi <= then.Range.Hi)
        {
            return this;
        }

        var (low, lowBy) = Range.Lo >= then.Range.Lo ? (Range.Lo, LowBy)
            : Range.Lo >= declared.Range.Lo ? (declared.Range.Lo, declared.LowBy)
            : (Interval.Any.Lo, []);
        var (high, highBy) = Range.Hi <= then.Range.Hi ? (Range.Hi, HighBy)
            : Range.Hi <= declared.Range.Hi ? (declared.Range.Hi, declared.HighBy)
            : (Interval.Any.Hi, []);
        return new(new(low, high), lowBy, highBy, []);
    }

    /// <summary>The reasons 0 is not among the values: those that leave it out between the ends, or those that bound an end past it.</summary>
    private IReadOnlyList<Reason> Excluding => Range.NoZero ? ZeroBy : Range.Lo > 0 ? LowBy : Range.Hi < 0 ? HighBy : [];

    public static IReadOnlyList<Reason> Union(IReadOnlyList<Reason> first, IReadOnlyList<Reason> second) => [.. first.Concat(second).Distinct()];
}
