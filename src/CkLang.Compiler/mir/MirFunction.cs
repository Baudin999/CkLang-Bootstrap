namespace CkLang.Compiler.Mir;

/// <summary>
/// A function in MIR: its symbol, the locals of its frame, local i being <c>Locals[i]</c>, the bytes of that frame, and
/// its basic blocks, block i being <c>Blocks[i]</c> and block 0 the entry.
/// </summary>
public sealed record MirFunction(string Symbol, IReadOnlyList<MirLocalDeclaration> Locals, int FrameBytes, IReadOnlyList<MirBlock> Blocks);
