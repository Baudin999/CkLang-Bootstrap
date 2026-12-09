using System.Globalization;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The floats a value of f32 or f64 may be at a point of a function: the numbers from <see cref="Lo"/> to
/// <see cref="Hi"/>, both included, as IEEE 754 orders them, so -0 and 0 are one and an end may be an infinity, and a
/// NaN when <see cref="Nan"/> holds. No number lies in it when Lo passes Hi. Every value of either format is a binary64
/// exactly, so a double holds each end; an end may lie between two values of the format, which bounds them all the same.
/// </summary>
public readonly record struct FloatRange(double Lo, double Hi, bool Nan) : IRange<FloatRange>
{
    /// <summary>Every float: each number, both infinities and a NaN.</summary>
    public static FloatRange Any { get; } = new(double.NegativeInfinity, double.PositiveInfinity, true);

    /// <summary>The one float <paramref name="value"/>: a number, or a NaN alone, which every NaN stands for.</summary>
    public static FloatRange Exactly(double value)
    {
        if (double.IsNaN(value))
        {
            return new(double.PositiveInfinity, double.NegativeInfinity, true);
        }

        return new(value, value, false);
    }

    /// <summary>Whether a number lies among the values.</summary>
    public bool Numbers => Lo <= Hi;

    /// <summary>Whether no float lies in it, a number or a NaN: no value reaches this point.</summary>
    public bool Empty => !Numbers && !Nan;

    /// <summary>The floats as a message reads them: `0 to 5`, `or a NaN` after them when it may be one, and `a NaN` alone.</summary>
    public override string ToString()
    {
        if (!Numbers)
        {
            return Nan ? "a NaN" : "no float";
        }

        var text = string.Create(CultureInfo.InvariantCulture, $"{Lo} to {Hi}");
        if (Nan)
        {
            text += " or a NaN";
        }

        return text;
    }

    /// <summary>A NaN is the value the floats may leave out; no end leaves it out, since it lies at none.</summary>
    bool IRange<FloatRange>.LeavesOut => !Nan;

    bool IRange<FloatRange>.LowLeavesOut => false;

    bool IRange<FloatRange>.HighLeavesOut => false;

    /// <summary>
    /// The same floats with each end the same to its sign: <see cref="Equals(FloatRange)"/> takes -0 and 0 as one end,
    /// as IEEE 754 orders them, though a message reads them apart.
    /// </summary>
    bool IRange<FloatRange>.Identical(FloatRange other)
    {
        if (Nan != other.Nan)
        {
            return false;
        }

        if (BitConverter.DoubleToInt64Bits(Lo) != BitConverter.DoubleToInt64Bits(other.Lo))
        {
            return false;
        }

        return BitConverter.DoubleToInt64Bits(Hi) == BitConverter.DoubleToInt64Bits(other.Hi);
    }

    /// <summary>The numbers between the ends, and a NaN, which no end leaves out.</summary>
    static FloatRange IRange<FloatRange>.Between(FloatRange low, FloatRange high) => new(low.Lo, high.Hi, true);

    int IRange<FloatRange>.CompareLow(FloatRange other) => Lo.CompareTo(other.Lo);

    int IRange<FloatRange>.CompareHigh(FloatRange other) => Hi.CompareTo(other.Hi);

    /// <summary>The floats both hold.</summary>
    public FloatRange Meet(FloatRange other) => new(Math.Max(Lo, other.Lo), Math.Min(Hi, other.Hi), Nan && other.Nan);

    /// <summary>Every float either holds.</summary>
    public FloatRange Hull(FloatRange other)
    {
        var nan = Nan || other.Nan;
        if (!Numbers)
        {
            return other with { Nan = nan };
        }

        if (!other.Numbers)
        {
            return this with { Nan = nan };
        }

        return new(Math.Min(Lo, other.Lo), Math.Max(Hi, other.Hi), nan);
    }

    /// <summary>Whether every float it holds lies in <paramref name="other"/>.</summary>
    public bool Inside(FloatRange other)
    {
        if (Nan && !other.Nan)
        {
            return false;
        }

        return !Numbers || (Lo >= other.Lo && Hi <= other.Hi);
    }

    /// <summary>
    /// The integers <paramref name="operation"/>, a rounding, takes these floats to. Each rounding only grows as its
    /// float grows, so the integers of the ends bound every other. A NaN rounds to no integer at all, which lies past
    /// every bound a check claims, as an infinity does: <see cref="Interval.Unbounded"/> at that end, and an integer
    /// past Int128 is taken at Int128's end, which lies past every bound all the same. No float rounds to none.
    /// </summary>
    public Interval Rounded(FloorOperation operation)
    {
        if (Nan)
        {
            return Interval.Unbounded;
        }

        if (!Numbers)
        {
            return new(1, 0);
        }

        return new(Integer(Round(operation, Lo)), Integer(Round(operation, Hi)));
    }

    /// <summary>The integral float <paramref name="operation"/> rounds <paramref name="value"/> to: toward 0, down, up, or to the nearest, a half away from 0.</summary>
    private static double Round(FloorOperation operation, double value) => operation switch
    {
        FloorOperation.FloatTruncate => Math.Truncate(value),
        FloorOperation.FloatFloor => Math.Floor(value),
        FloorOperation.FloatCeil => Math.Ceiling(value),
        FloorOperation.FloatRound => Math.Round(value, MidpointRounding.AwayFromZero),
        _ => throw new InvalidOperationException($"compiler bug: {operation} rounds no float"),
    };

    /// <summary>The integer <paramref name="whole"/>, an integral float or an infinity, taken at Int128's end past it.</summary>
    private static Int128 Integer(double whole)
    {
        if (whole <= (double)Int128.MinValue)
        {
            return Int128.MinValue;
        }

        if (whole >= (double)Int128.MaxValue)
        {
            return Int128.MaxValue;
        }

        return (Int128)whole;
    }
}
