namespace CkLang.Compiler.Mir;

/// <summary>
/// A function in MIR: its symbol, the typed locals of its frame, local i being <c>Locals[i]</c>, and its basic blocks,
/// block i being <c>Blocks[i]</c> and block 0 the entry.
/// </summary>
public sealed record MirFunction(string Symbol, IReadOnlyList<MirLocalDeclaration> Locals, IReadOnlyList<MirBlock> Blocks);
