using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The exact answers of the shifts over operands known by intervals: a value inside the format the shift works at, and
/// an amount of any integer type, of which the shift runs on those from 0 up to the width less 1 alone, as the check
/// before it holds the amount. Each answer is the least interval that holds every answer the shift gives, as
/// <see cref="FloorOperations.Fold"/> computes it, lies inside the format, and leaves no 0 out: the hull of the answers
/// of the amounts is spanned, 0 among it, even where no amount answers 0.
/// </summary>
public static class Shifts
{
    /// <summary>
    /// The answers of a value of <paramref name="values"/> shifted left by an amount of <paramref name="amounts"/>, from
    /// 0 up to the width less 1, the bits shifted past the width gone. A shift by n keeps the low bits less n of the
    /// value, read in a format of those bits signed as the format is, then multiplies them by 2^n.
    /// </summary>
    public static Interval Left(IntegerFormat at, Interval values, Interval amounts)
    {
        var answers = new Interval(1, 0);
        var by = Inside(at, amounts);
        for (var amount = by.Lo; amount <= by.Hi; amount++)
        {
            var kept = Wrapped(values, new IntegerFormat(at.Bits - (int)amount, at.Signed));
            var shifted = new Interval(kept.Lo << (int)amount, kept.Hi << (int)amount);
            answers = answers.Hull(shifted);
        }

        return answers.Spanned;
    }

    /// <summary>
    /// The answers of a value of <paramref name="values"/> shifted right by an amount of <paramref name="amounts"/>, from
    /// 0 up to the width less 1: the value divided by 2^amount, rounded down, as a signed shift keeps the sign and an
    /// unsigned value has none. The answer grows with the value, and moves toward 0 or -1 as the amount grows, so the
    /// answers at the four corners hold the least and the greatest.
    /// </summary>
    public static Interval Right(IntegerFormat at, Interval values, Interval amounts)
    {
        var by = Inside(at, amounts);
        if (by.Empty)
        {
            return by;
        }

        Int128[] corners = [values.Lo >> (int)by.Lo, values.Lo >> (int)by.Hi, values.Hi >> (int)by.Lo, values.Hi >> (int)by.Hi];
        return new(corners.Min(), corners.Max());
    }

    /// <summary>
    /// The amounts of <paramref name="amounts"/> a shift at <paramref name="at"/> runs on: from 0 up to the width less 1,
    /// as the check before the shift holds it.
    /// </summary>
    private static Interval Inside(IntegerFormat at, Interval amounts) => new(Int128.Max(amounts.Lo, 0), Int128.Min(amounts.Hi, at.Bits - 1));

    /// <summary>
    /// The values of <paramref name="values"/> taken modulo 2^bits of <paramref name="into"/> into the values it holds.
    /// Values that lie in one lap of 2^bits from its least keep their order and their distance; values across two laps
    /// reach both its greatest and its least, so they answer every value of it.
    /// </summary>
    private static Interval Wrapped(Interval values, IntegerFormat into)
    {
        var span = Int128.One << into.Bits;
        var lap = Lap(values.Lo - into.Min, span);
        if (lap != Lap(values.Hi - into.Min, span))
        {
            return Interval.Of(into);
        }

        var back = lap * span;
        return new(values.Lo - back, values.Hi - back);
    }

    /// <summary>Which lap of <paramref name="span"/> from 0 <paramref name="distance"/> lies in: its quotient rounded down.</summary>
    private static Int128 Lap(Int128 distance, Int128 span)
    {
        var (lap, left) = Int128.DivRem(distance, span);
        if (left < 0)
        {
            lap--;
        }

        return lap;
    }
}
