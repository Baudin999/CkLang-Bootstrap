using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What is known of a value of f32 or f64 at a point: the floats it may be, as <see cref="FloatRange"/> says, the
/// reasons that bound each end, and the reasons it is no NaN. An end at an infinity needs no reason, and neither does a
/// NaN it may be.
/// </summary>
public sealed class KnownFloat : KnownRange<KnownFloat, FloatRange>
{
    public KnownFloat(FloatRange range, IReadOnlyList<Reason> lowBy, IReadOnlyList<Reason> highBy, IReadOnlyList<Reason> numberBy)
        : base(range, lowBy, highBy, numberBy)
    {
    }

    /// <summary>Every float, for no reason.</summary>
    public static KnownFloat Any { get; } = new(FloatRange.Any, [], [], []);

    /// <summary>The one float <paramref name="value"/>, which needs no reason.</summary>
    public static KnownFloat Exactly(double value) => new(FloatRange.Exactly(value), [], [], []);

    /// <summary>
    /// What is known of the integer <paramref name="operation"/>, a rounding, takes the float to: each end bound by the
    /// reasons of the same end of the float and by those that it is no NaN, which rounds to none.
    /// </summary>
    public KnownInteger Rounded(FloorOperation operation) =>
        new(Range.Rounded(operation), Union(LowBy, LeftOutBy), Union(HighBy, LeftOutBy), []);

    private protected override KnownFloat With(FloatRange range, IReadOnlyList<Reason> lowBy, IReadOnlyList<Reason> highBy, IReadOnlyList<Reason> leftOutBy) =>
        new(range, lowBy, highBy, leftOutBy);
}
