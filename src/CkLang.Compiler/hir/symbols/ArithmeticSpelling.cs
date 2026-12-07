using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// The named functions of arithmetic whose answer may not fit its type, each spelled on an integer type T and holding
/// one value e of T: `T::checked(e)`, `T::wrap(e)` and `T::clamp(e)`. Inside e, a claim of its arithmetic that the
/// function answers fails into a value instead of raising, and the name says which value. They differ only in that:
/// <see cref="ArithmeticSpellings"/> says which claims each answers, and the lowering builds each answer.
/// </summary>
public enum ArithmeticSpelling
{
    /// <summary>`checked` answers every claim, with the stdlib's `IntegerBound` of the first that fails.</summary>
    Checked,

    /// <summary>`wrap` cuts an answer past T back modulo 2^bits into T's range, as two's complement does.</summary>
    Wrap,

    /// <summary>`clamp` cuts an answer past T back to T's least or greatest value, on the side it passed.</summary>
    Clamp,
}

/// <summary>What every stage asks of an <see cref="ArithmeticSpelling"/>: its name, and the one rule of which claims it answers.</summary>
public static class ArithmeticSpellings
{
    private static readonly IReadOnlyList<(ArithmeticSpelling Spelling, string Name, string Kind)> Names =
    [
        (ArithmeticSpelling.Checked, "checked", "checked"),
        (ArithmeticSpelling.Wrap, "wrap", "wrapping"),
        (ArithmeticSpelling.Clamp, "clamp", "clamping"),
    ];

    /// <summary>The spelling the last name of a path <paramref name="name"/> calls, or null for any other name.</summary>
    public static ArithmeticSpelling? Named(string name)
    {
        foreach (var each in Names)
        {
            if (each.Name == name)
            {
                return each.Spelling;
            }
        }

        return null;
    }

    /// <summary>The name a path calls <paramref name="spelling"/> by, as `checked`.</summary>
    public static string Name(this ArithmeticSpelling spelling) => Names.Single(each => each.Spelling == spelling).Name;

    /// <summary>The arithmetic <paramref name="spelling"/> is, as `checked` or `wrapping`, which a refusal names.</summary>
    public static string Kind(this ArithmeticSpelling spelling) => Names.Single(each => each.Spelling == spelling).Kind;

    /// <summary>
    /// Whether <paramref name="spelling"/> answers a failed claim of <paramref name="kind"/> as a value. `checked`
    /// answers every claim of T's arithmetic, each by its variant of `IntegerBound`. `wrap` and `clamp` answer an
    /// overflow alone: a divisor of 0 and a shift's amount outside the width have no answer to cut back, so they stay
    /// claims that raise, as outside. A float rounded to no integer is no arithmetic of T, so none of the three answers
    /// it, and its claim raises.
    /// </summary>
    public static bool Answers(this ArithmeticSpelling spelling, RaiseKind kind)
    {
        if (kind == RaiseKind.RoundedPastType)
        {
            return false;
        }

        if (kind == RaiseKind.IntegerOverflow)
        {
            return true;
        }

        return spelling == ArithmeticSpelling.Checked;
    }
}
