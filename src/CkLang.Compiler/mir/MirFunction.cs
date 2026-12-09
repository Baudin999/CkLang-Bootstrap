using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// A function in MIR: where the source declares it, its locals, local i being <c>Locals[i]</c>, the locals its
/// parameters arrive in, in order, a closure among them before closure conversion spreads it, and its basic blocks,
/// block i being <c>Blocks[i]</c> and block 0 the entry. <see cref="Source"/> is the declaration, the function's or the
/// lambda's. <see cref="Recursion"/> is the recursion whose levels it counts, or null for a function that counts none.
/// <see cref="Returns"/> is the type of the word it returns, its declared result, or null for a function that returns
/// none, its value stored in bytes written through the pointer its caller passes.
/// </summary>
public sealed record MirFunction(MirFunctionName Name, IReadOnlyList<MirLocalDeclaration> Locals, IReadOnlyList<MirLocal> Parameters,
    IReadOnlyList<MirBlock> Blocks, SourceId Source, MirRecursion? Recursion, TypeId? Returns)
{
    /// <summary>Where its frame waits when a call of it stops at a <see cref="MirPause"/>, or null for a function that never stops.</summary>
    public MirHome? Home { get; init; }

    /// <summary>
    /// How many of its last parameters carry counts of levels, of its own recursion and of each it passes on: words its
    /// callers count as the program runs, which no source names.
    /// </summary>
    public int Counts { get; init; }

    /// <summary>Every call the function makes, in the order of its blocks: each ends the block it is in.</summary>
    public IEnumerable<MirCall> Calls => Blocks.Select(block => block.Terminator).OfType<MirCall>();
}
