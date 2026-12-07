using System.Numerics;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What is known of a word that is no float at a point: the integers its type reads it as, as <see cref="Interval"/>
/// says, the reasons that bound each end, and the reasons 0 is left out from between them.
/// </summary>
public sealed class KnownInteger : KnownRange<KnownInteger, Interval>
{
    public KnownInteger(Interval range, IReadOnlyList<Reason> lowBy, IReadOnlyList<Reason> highBy, IReadOnlyList<Reason> zeroBy)
        : base(range, lowBy, highBy, zeroBy)
    {
    }

    /// <summary>The values of <paramref name="range"/>, both ends and any 0 left out bound by <paramref name="by"/>.</summary>
    public static KnownInteger Of(Interval range, IReadOnlyList<Reason> by) => new(range, by, by, by);

    /// <summary>The sums of a value of these and one of <paramref name="other"/>: each end bound by the same end of both.</summary>
    public KnownInteger Plus(KnownInteger other) => new(Range.Plus(other.Range), Union(LowBy, other.LowBy), Union(HighBy, other.HighBy), []);

    /// <summary>
    /// The differences of a value of these less one of <paramref name="other"/>: each end bound by the same end of these
    /// and the other end of <paramref name="other"/>.
    /// </summary>
    public KnownInteger Minus(KnownInteger other) => new(Range.Minus(other.Range), Union(LowBy, other.HighBy), Union(HighBy, other.LowBy), []);

    /// <summary>The negations of these values: each end bound by the other end.</summary>
    public KnownInteger Negated => new(Range.Negated, HighBy, LowBy, []);

    /// <summary>
    /// What moves of these values, one on each of up to <paramref name="passes"/> passes of a loop, add up to, each end
    /// no further than <paramref name="most"/> from 0. A move never below 0 adds no less than 0, whatever the passes, so
    /// that end is bound by <paramref name="moved"/> with no count of passes and the reasons of this end; an end the
    /// moves pass is bound by <paramref name="moved"/> with the count, the reasons of this end and those of the passes,
    /// or lies at <paramref name="most"/> when no count bounds them. Moves of only 0 add 0, for no reason.
    /// </summary>
    public KnownInteger Across(Passes? passes, Func<Int128?, Reason> moved, Int128 most)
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

    private protected override KnownInteger With(Interval range, IReadOnlyList<Reason> lowBy, IReadOnlyList<Reason> highBy, IReadOnlyList<Reason> leftOutBy) =>
        new(range, lowBy, highBy, leftOutBy);
}
