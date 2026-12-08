using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>A basic block: straight-line statements, then exactly one terminator, and the place in the source it starts the work of.</summary>
public sealed record MirBlock(IReadOnlyList<MirStatement> Statements, MirTerminator Terminator, SourceId Source)
{
    /// <summary>The branch of a written `if` the block starts, its `then` or its `else` block, or null for any other block.</summary>
    public SourceId? Arm { get; init; }
}
