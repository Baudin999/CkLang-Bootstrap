using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>The one value a Bool holds on each truth, and the truth a Bool known by its values holds.</summary>
public static class Truths
{
    /// <summary>What a Bool that holds the truth <paramref name="holds"/> is known as: its one value.</summary>
    public static KnownInteger Known(bool holds) => KnownInteger.Of(Interval.Exactly(ConcreteBool.Truth(holds)), []);

    /// <summary>The truth a Bool known as <paramref name="known"/> holds when it holds one value, or null when it may hold either.</summary>
    public static bool? Held(Known known)
    {
        var range = known.Integer.Range;
        if (range.Lo != range.Hi)
        {
            return null;
        }

        return range.Lo == ConcreteBool.True;
    }
}
