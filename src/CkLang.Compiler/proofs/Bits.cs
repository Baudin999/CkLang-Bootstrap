using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The exact answers of `and`, `or`, `xor` and `not` over operands known by intervals inside the format the operation
/// works at: the least interval that holds every answer the operation gives, as <see cref="FloorOperations.Fold"/>
/// computes it, over every pair of operand values. Every answer lies inside the format, and none leaves 0 out: the hull
/// of the answers of the pairs of signs is spanned, 0 among it, even where no pair answers 0.
/// </summary>
public static class Bits
{
    /// <summary>The answers of `and` over a value of <paramref name="left"/> and one of <paramref name="right"/>.</summary>
    public static Interval And(IntegerFormat at, Interval left, Interval right) => OverSigns(at, left, right, Anded);

    /// <summary>The answers of `or` over a value of <paramref name="left"/> and one of <paramref name="right"/>.</summary>
    public static Interval Or(IntegerFormat at, Interval left, Interval right) => OverSigns(at, left, right, Ored);

    /// <summary>The answers of `xor` over a value of <paramref name="left"/> and one of <paramref name="right"/>.</summary>
    public static Interval Xor(IntegerFormat at, Interval left, Interval right) => OverSigns(at, left, right, Xored);

    /// <summary>
    /// The answers of `not` over a value of <paramref name="values"/>: every bit flipped, which is -1 less the value in a
    /// signed format and the format's greatest less the value in an unsigned one, so the least and the greatest of the
    /// format added up less the value in both.
    /// </summary>
    public static Interval Not(IntegerFormat at, Interval values) => Interval.Exactly(at.Min + at.Max).Minus(values);

    /// <summary>
    /// The answers of an operation over the bit patterns of a value of <paramref name="left"/> and one of
    /// <paramref name="right"/>, which <paramref name="patterned"/> bounds over runs of patterns given the pattern of
    /// every bit set. A signed format reads a pattern whose top bit is set as the value less 2^bits. Over the values of
    /// one sign the patterns run in the order of the values, and over each pair of signs every answer has the same top
    /// bit, so the least and greatest patterns of each pair are its least and greatest values.
    /// </summary>
    private static Interval OverSigns(IntegerFormat at, Interval left, Interval right, Func<Interval, Interval, Int128, Interval> patterned)
    {
        var all = (Int128.One << at.Bits) - 1;
        var answers = new Interval(1, 0);
        foreach (var lefts in Patterns(at, left))
        {
            foreach (var rights in Patterns(at, right))
            {
                var patterns = patterned(lefts, rights, all);
                answers = answers.Hull(Values(at, patterns));
            }
        }

        return answers.Spanned;
    }

    /// <summary>
    /// The bit patterns of <paramref name="values"/> at <paramref name="at"/>, one run for each sign: a value below 0
    /// is the pattern 2^bits above it.
    /// </summary>
    private static List<Interval> Patterns(IntegerFormat at, Interval values)
    {
        var span = Int128.One << at.Bits;
        var patterns = new List<Interval>();
        if (values.Lo < 0)
        {
            patterns.Add(new(values.Lo + span, Int128.Min(values.Hi, -1) + span));
        }

        if (values.Hi >= 0)
        {
            patterns.Add(new(Int128.Max(values.Lo, 0), values.Hi));
        }

        return patterns;
    }

    /// <summary>The values a run of <paramref name="patterns"/> of one top bit is read as at <paramref name="at"/>.</summary>
    private static Interval Values(IntegerFormat at, Interval patterns)
    {
        if (patterns.Lo <= at.Max)
        {
            return patterns;
        }

        var span = Int128.One << at.Bits;
        return new(patterns.Lo - span, patterns.Hi - span);
    }

    /// <summary>The least and the greatest `and` of a pattern of <paramref name="left"/> and one of <paramref name="right"/>.</summary>
    private static Interval Anded(Interval left, Interval right, Int128 all)
    {
        var top = (all >> 1) + 1;
        return new(LeastAnd(left, right, top), GreatestAnd(left, right, top));
    }

    /// <summary>
    /// The least and the greatest `or` of a pattern of <paramref name="left"/> and one of <paramref name="right"/>: the
    /// `and` of the patterns with every bit flipped, flipped back, as flipping every bit reverses the order of patterns.
    /// </summary>
    private static Interval Ored(Interval left, Interval right, Int128 all)
    {
        var flipped = Anded(Flipped(left, all), Flipped(right, all), all);
        return Flipped(flipped, all);
    }

    /// <summary>
    /// The least and the greatest `xor` of a pattern of <paramref name="left"/> and one of <paramref name="right"/>, as
    /// Warren's Hacker's Delight, 4-3, finds them from the bounds of `and`: `x xor y` is `x and not y` or `not x and y`,
    /// its least is the `or` of the least of each, and its greatest the greatest `or` of a value up to the greatest of
    /// each.
    /// </summary>
    private static Interval Xored(Interval left, Interval right, Int128 all)
    {
        var leftAlone = Anded(left, Flipped(right, all), all);
        var rightAlone = Anded(Flipped(left, all), right, all);
        var greatest = Ored(new(0, leftAlone.Hi), new(0, rightAlone.Hi), all);
        return new(leftAlone.Lo | rightAlone.Lo, greatest.Hi);
    }

    /// <summary>The patterns of <paramref name="patterns"/> with each of the bits of <paramref name="all"/> flipped.</summary>
    private static Interval Flipped(Interval patterns, Int128 all) => new(all - patterns.Hi, all - patterns.Lo);

    /// <summary>
    /// The least `and` of a pattern of <paramref name="left"/> and one of <paramref name="right"/>, as Hacker's Delight,
    /// 4-3, finds it: from the top bit down, the first bit clear in both least patterns that either may set, clearing
    /// every bit below it, leaves the fewest bits set in common.
    /// </summary>
    private static Int128 LeastAnd(Interval left, Interval right, Int128 top)
    {
        for (var bit = top; bit != 0; bit >>= 1)
        {
            if ((~left.Lo & ~right.Lo & bit) == 0)
            {
                continue;
            }

            var raised = (left.Lo | bit) & -bit;
            if (raised <= left.Hi)
            {
                return raised & right.Lo;
            }

            raised = (right.Lo | bit) & -bit;
            if (raised <= right.Hi)
            {
                return left.Lo & raised;
            }
        }

        return left.Lo & right.Lo;
    }

    /// <summary>
    /// The greatest `and` of a pattern of <paramref name="left"/> and one of <paramref name="right"/>, as Hacker's
    /// Delight, 4-3, finds it: from the top bit down, the first bit set in one greatest pattern and clear in the other
    /// may be cleared in the first and every bit below it set, when the first stays in its interval.
    /// </summary>
    private static Int128 GreatestAnd(Interval left, Interval right, Int128 top)
    {
        for (var bit = top; bit != 0; bit >>= 1)
        {
            if ((left.Hi & ~right.Hi & bit) != 0)
            {
                var lowered = (left.Hi & ~bit) | (bit - 1);
                if (lowered >= left.Lo)
                {
                    return lowered & right.Hi;
                }
            }
            else if ((~left.Hi & right.Hi & bit) != 0)
            {
                var lowered = (right.Hi & ~bit) | (bit - 1);
                if (lowered >= right.Lo)
                {
                    return left.Hi & lowered;
                }
            }
        }

        return left.Hi & right.Hi;
    }
}
