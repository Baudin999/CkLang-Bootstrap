namespace CkLang.Compiler.Mir;

/// <summary>
/// A function in MIR: where the source declares it, its locals, local i being <c>Locals[i]</c>, the locals its
/// parameters arrive in, in order, and its basic blocks, block i being <c>Blocks[i]</c> and block 0 the entry.
/// </summary>
public sealed record MirFunction(MirFunctionName Name, IReadOnlyList<MirLocalDeclaration> Locals, IReadOnlyList<MirLocal> Parameters,
    IReadOnlyList<MirBlock> Blocks);
