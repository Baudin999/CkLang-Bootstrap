using System.Numerics;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What is known of the value a local holds at a point: the values it may hold, and apart from them the reasons that
/// bound each end, and the reasons that leave 0 out from between them, each once, in the order they first bound it. An
/// end at an end of <see cref="Interval.Any"/> needs no reason. A float's word is no integer, so of a float the range
/// is any word, and <see cref="Float"/> knows its value. Only <see cref="Range"/> and the float's range decide a proof
/// and the walk's fixed point; the reasons only name it.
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

    /// <summary>What is known of the float the word holds, or null when nothing is: any float, as of an integer's word.</summary>
    public KnownFloat? Float { get; init; }

    /// <summary>Whether no value is known to lie here, an integer or a float: no path reaches the point.</summary>
    public bool None => Range.Empty || Float is { Range.Empty: true };

    /// <summary>The values of <paramref name="range"/>, both ends and any 0 left out bound by <paramref name="by"/>.</summary>
    public static Known Of(Interval range, IReadOnlyList<Reason> by) => new(range, by, by, by);

    /// <summary>Every reason that bounds the values.</summary>
    public IReadOnlyList<Reason> By => Union(Union(LowBy, HighBy), ZeroBy);

    /// <summary>What holds on either of two paths: every value either allows, each end and a 0 left out bound by the reasons of both.</summary>
    public Known Join(Known other)
    {
        if (Range.Empty)
        {
            return other;
        }

        if (other.Range.Empty)
        {
            return this;
        }

        var joined = new Known(Range.Hull(other.Range), Union(LowBy, other.LowBy), Union(HighBy, other.HighBy), Union(Excluding, other.Excluding));
        if (Float is not { } mine || other.Float is not { } theirs)
        {
            return joined;
        }

        return joined with { Float = mine.Join(theirs) };
    }

    /// <summary>
    /// The values that also lie in <paramref name="bound"/>: each end it moves takes the bound's reasons, and an end it
    /// leaves keeps its own, so a reason that bounds nothing is not named. A 0 either leaves out stays out, for the
    /// reasons of the one that left it out first, and an end at 0 moves past it for those reasons too. A float lies in
    /// what both know of it.
    /// </summary>
    public Known Meet(Known bound)
    {
        var (low, lowBy) = bound.Range.Lo > Range.Lo ? (bound.Range.Lo, bound.LowBy) : (Range.Lo, LowBy);
        var (high, highBy) = bound.Range.Hi < Range.Hi ? (bound.Range.Hi, bound.HighBy) : (Range.Hi, HighBy);
        var met = Range.Meet(bound.Range);
        var zeroBy = Range.NoZero ? ZeroBy : bound.ZeroBy;
        if (met.Lo != low)
        {
            lowBy = Union(lowBy, zeroBy);
        }

        if (met.Hi != high)
        {
            highBy = Union(highBy, zeroBy);
        }

        return new Known(met, lowBy, highBy, zeroBy) { Float = MetFloat(bound.Float) };
    }

    /// <summary>What is known of the float both this and a bound that knows <paramref name="bound"/> of it say.</summary>
    private KnownFloat? MetFloat(KnownFloat? bound)
    {
        if (Float is null)
        {
            return bound;
        }

        if (bound is null)
        {
            return Float;
        }

        return Float.Meet(bound);
    }

    /// <summary>
    /// These values once a loop came back to them as <paramref name="then"/> and they still grow: each end that moved
    /// goes to <paramref name="declared"/>'s end and its reasons, and past that to the end of <see cref="Interval.Any"/>.
    /// Values whose ends did not move stay as they are; once an end moves, a 0 left out is let in again. A float that
    /// still grows may be any float.
    /// </summary>
    public Known Widened(Known then, Known declared)
    {
        var known = WidenedRange(then, declared);
        if (Float is { } now && then.Float is { } before && now.Range.Inside(before.Range))
        {
            return known with { Float = now };
        }

        return known with { Float = null };
    }

    /// <summary>These values, the integer range widened as <see cref="Widened"/> says.</summary>
    private Known WidenedRange(Known then, Known declared)
    {
        if (Range.Lo >= then.Range.Lo && Range.Hi <= then.Range.Hi)
        {
            return this;
        }

        var low = Interval.Any.Lo;
        IReadOnlyList<Reason> lowBy = [];
        if (Range.Lo >= then.Range.Lo)
        {
            low = Range.Lo;
            lowBy = LowBy;
        }
        else if (Range.Lo >= declared.Range.Lo)
        {
            low = declared.Range.Lo;
            lowBy = declared.LowBy;
        }

        var high = Interval.Any.Hi;
        IReadOnlyList<Reason> highBy = [];
        if (Range.Hi <= then.Range.Hi)
        {
            high = Range.Hi;
            highBy = HighBy;
        }
        else if (Range.Hi <= declared.Range.Hi)
        {
            high = declared.Range.Hi;
            highBy = declared.HighBy;
        }

        return new(new(low, high), lowBy, highBy, []);
    }

    /// <summary>The sums of a value of these and one of <paramref name="other"/>: each end bound by the same end of both.</summary>
    public Known Plus(Known other) => new(Range.Plus(other.Range), Union(LowBy, other.LowBy), Union(HighBy, other.HighBy), []);

    /// <summary>
    /// The differences of a value of these less one of <paramref name="other"/>: each end bound by the same end of these
    /// and the other end of <paramref name="other"/>.
    /// </summary>
    public Known Minus(Known other) => new(Range.Minus(other.Range), Union(LowBy, other.HighBy), Union(HighBy, other.LowBy), []);

    /// <summary>The negations of these values: each end bound by the other end.</summary>
    public Known Negated => new(Range.Negated, HighBy, LowBy, []);

    /// <summary>
    /// What moves of these values, one on each of up to <paramref name="passes"/> passes of a loop, add up to, each end
    /// no further than <paramref name="most"/> from 0. A move never below 0 adds no less than 0, whatever the passes, so
    /// that end is bound by <paramref name="moved"/> with no count of passes and the reasons of this end; an end the
    /// moves pass is bound by <paramref name="moved"/> with the count, the reasons of this end and those of the passes,
    /// or lies at <paramref name="most"/> when no count bounds them. Moves of only 0 add 0, for no reason.
    /// </summary>
    public Known Across(Passes? passes, Func<Int128?, Reason> moved, Int128 most)
    {
        if (Range is { Lo: var still, Hi: var too } && still == 0 && too == 0)
        {
            return this;
        }

        var (low, lowBy) = Range.Lo >= 0 ? (BigInteger.Zero, Union([moved(null)], LowBy))
            : passes is { } lower ? ((BigInteger)lower.Most * Range.Lo, Union(Union([moved(lower.Most)], LowBy), lower.By))
            : (-most, []);
        var (high, highBy) = Range.Hi <= 0 ? (BigInteger.Zero, Union([moved(null)], HighBy))
            : passes is { } higher ? ((BigInteger)higher.Most * Range.Hi, Union(Union([moved(higher.Most)], HighBy), higher.By))
            : (most, []);
        return new(new((Int128)BigInteger.Clamp(low, -most, most), (Int128)BigInteger.Clamp(high, -most, most)), lowBy, highBy, []);
    }

    /// <summary>These values, for no reason at all.</summary>
    public Known Unreasoned => new(Range, [], [], []) { Float = Float?.Unreasoned };

    /// <summary>Whether <paramref name="other"/> holds the same values as these, an integer's and a float's, whatever reasons bound them.</summary>
    public bool SameValues(Known other) => Range == other.Range && Float?.Range == other.Float?.Range;

    /// <summary>Whether <paramref name="other"/> holds the same values as these for the same reasons.</summary>
    public bool Same(Known other)
    {
        var integer = Range == other.Range && LowBy.SequenceEqual(other.LowBy) && HighBy.SequenceEqual(other.HighBy) && ZeroBy.SequenceEqual(other.ZeroBy);
        if (!integer)
        {
            return false;
        }

        if (Float is null || other.Float is null)
        {
            return Float is null && other.Float is null;
        }

        return Float.Same(other.Float);
    }

    /// <summary>The reasons 0 is not among the values: those that leave it out between the ends, or those that bound an end past it.</summary>
    private IReadOnlyList<Reason> Excluding => Range.NoZero ? ZeroBy : Range.Lo > 0 ? LowBy : Range.Hi < 0 ? HighBy : [];

    public static IReadOnlyList<Reason> Union(IReadOnlyList<Reason> first, IReadOnlyList<Reason> second) => [.. first.Concat(second).Distinct()];
}
