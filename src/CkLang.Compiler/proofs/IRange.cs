namespace CkLang.Compiler.Proofs;

/// <summary>
/// The values of one kind a word may hold at a point: those from a low end to a high end, and when
/// <see cref="LeavesOut"/> holds, all of them but the one value the kind may leave out from between its ends, 0 of the
/// integers or a NaN of the floats. <see cref="Interval"/> and <see cref="FloatRange"/> are the two kinds, so
/// <see cref="KnownRange{TSelf, TRange}"/> keeps the reasons that bound each end once for both.
/// </summary>
public interface IRange<TSelf> : IEquatable<TSelf>
    where TSelf : struct, IRange<TSelf>
{
    /// <summary>Every value of the kind: its ends need no reason.</summary>
    static abstract TSelf Any { get; }

    /// <summary>The values from the low end of <paramref name="low"/> to the high end of <paramref name="high"/>, none left out.</summary>
    static abstract TSelf Between(TSelf low, TSelf high);

    /// <summary>Whether no value lies in it: no path reaches the point.</summary>
    bool Empty { get; }

    /// <summary>Whether the value the kind may leave out is left out from between the ends.</summary>
    bool LeavesOut { get; }

    /// <summary>Whether the low end lies above the value the kind may leave out, so the end leaves it out.</summary>
    bool LowLeavesOut { get; }

    /// <summary>Whether the high end lies below the value the kind may leave out, so the end leaves it out.</summary>
    bool HighLeavesOut { get; }

    /// <summary>Below 0 when the low end lies below that of <paramref name="other"/>, 0 when at it, and above 0 when above it.</summary>
    int CompareLow(TSelf other);

    /// <summary>Below 0 when the high end lies below that of <paramref name="other"/>, 0 when at it, and above 0 when above it.</summary>
    int CompareHigh(TSelf other);

    /// <summary>The values both hold.</summary>
    TSelf Meet(TSelf other);

    /// <summary>Every value either holds.</summary>
    TSelf Hull(TSelf other);

    /// <summary>Whether no value lies outside <paramref name="other"/>.</summary>
    bool Inside(TSelf other);

    /// <summary>
    /// Whether <paramref name="other"/> is these values with every end written the same, as a message reads it.
    /// </summary>
    bool Identical(TSelf other);
}
