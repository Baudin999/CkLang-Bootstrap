using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What is known of the float a value of f32 or f64 is at a point: the floats it may be, and apart from them the
/// reasons that bound each end and the reasons it is no NaN, each once, in the order they first bound it. An end at an
/// infinity needs no reason, and neither does a NaN it may be. Only <see cref="Range"/> decides a proof and the walk's
/// fixed point; the reasons only name it.
/// </summary>
public sealed record KnownFloat
{
    public KnownFloat(FloatRange range, IReadOnlyList<Reason> lowBy, IReadOnlyList<Reason> highBy, IReadOnlyList<Reason> numberBy)
    {
        Range = range;
        LowBy = double.IsNegativeInfinity(range.Lo) ? [] : lowBy;
        HighBy = double.IsPositiveInfinity(range.Hi) ? [] : highBy;
        NumberBy = range.Nan ? [] : numberBy;
    }

    public FloatRange Range { get; }

    public IReadOnlyList<Reason> LowBy { get; }

    public IReadOnlyList<Reason> HighBy { get; }

    /// <summary>The reasons it is no NaN, when it is not.</summary>
    public IReadOnlyList<Reason> NumberBy { get; }

    /// <summary>Every float, for no reason.</summary>
    public static KnownFloat Any { get; } = new(FloatRange.Any, [], [], []);

    /// <summary>The one float <paramref name="value"/>, which needs no reason.</summary>
    public static KnownFloat Exactly(double value) => new(FloatRange.Exactly(value), [], [], []);

    /// <summary>What holds on either of two paths: every float either allows, each end and a NaN left out bound by the reasons of both.</summary>
    public KnownFloat Join(KnownFloat other) =>
        new(Range.Hull(other.Range), Known.Union(LowBy, other.LowBy), Known.Union(HighBy, other.HighBy), Known.Union(NumberBy, other.NumberBy));

    /// <summary>
    /// The floats that also lie in <paramref name="bound"/>: each end it moves takes the bound's reasons, and an end it
    /// leaves keeps its own. A NaN either leaves out stays out, for the reasons of the one that left it out first.
    /// </summary>
    public KnownFloat Meet(KnownFloat bound)
    {
        var lowBy = bound.Range.Lo > Range.Lo ? bound.LowBy : LowBy;
        var highBy = bound.Range.Hi < Range.Hi ? bound.HighBy : HighBy;
        var numberBy = Range.Nan ? bound.NumberBy : NumberBy;
        return new(Range.Meet(bound.Range), lowBy, highBy, numberBy);
    }

    /// <summary>
    /// What is known of the integer <paramref name="operation"/>, a rounding, takes the float to: each end bound by the
    /// reasons of the same end of the float and by those that it is no NaN, which rounds to none.
    /// </summary>
    public Known Rounded(FloorOperation operation) =>
        new(Range.Rounded(operation), Known.Union(LowBy, NumberBy), Known.Union(HighBy, NumberBy), []);

    /// <summary>These floats, for no reason at all.</summary>
    public KnownFloat Unreasoned => new(Range, [], [], []);

    /// <summary>Whether <paramref name="other"/> holds the same floats as these for the same reasons.</summary>
    public bool Same(KnownFloat other) =>
        Range == other.Range && LowBy.SequenceEqual(other.LowBy) && HighBy.SequenceEqual(other.HighBy) && NumberBy.SequenceEqual(other.NumberBy);
}
