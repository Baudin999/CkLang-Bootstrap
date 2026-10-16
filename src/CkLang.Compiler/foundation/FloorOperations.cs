namespace CkLang.Compiler.Foundation;

/// <summary>What every stage asks of a <see cref="FloorOperation"/>.</summary>
public static class FloorOperations
{
    private static readonly IReadOnlySet<FloorOperation> Comparisons = new HashSet<FloorOperation>
    {
        FloorOperation.Equal, FloorOperation.NotEqual, FloorOperation.SignedLess, FloorOperation.SignedLessOrEqual,
        FloorOperation.SignedGreater, FloorOperation.SignedGreaterOrEqual, FloorOperation.UnsignedLess,
        FloorOperation.UnsignedLessOrEqual, FloorOperation.UnsignedGreater, FloorOperation.UnsignedGreaterOrEqual,
    };

    /// <summary>Whether the operation compares two values and answers 1 or 0, so a branch can take it as its test.</summary>
    public static bool Compares(FloorOperation operation) => Comparisons.Contains(operation);
}
