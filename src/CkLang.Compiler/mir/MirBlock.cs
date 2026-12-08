using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>A basic block: straight-line statements, then exactly one terminator, and the place in the source it starts the work of.</summary>
public sealed record MirBlock(IReadOnlyList<MirStatement> Statements, MirTerminator Terminator, SourceId Source)
{
    /// <summary>
    /// The written arm the block starts, the `then` or the `else` block of an `if` or an arm of a `match` the subject
    /// chooses between, or null for any other block.
    /// </summary>
    public SourceId? Arm { get; init; }
}
