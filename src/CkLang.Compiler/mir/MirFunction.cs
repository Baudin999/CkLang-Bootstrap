namespace CkLang.Compiler.Mir;

/// <summary>
/// A function in MIR: where the source declares it, the locals of its frame, local i being <c>Locals[i]</c>, the locals its parameters
/// arrive in, in order, the bytes of its frame, and its basic blocks, block i being <c>Blocks[i]</c> and block 0 the
/// entry.
/// </summary>
public sealed record MirFunction(MirFunctionName Name, IReadOnlyList<MirLocalDeclaration> Locals, IReadOnlyList<MirLocal> Parameters, int FrameBytes,
    IReadOnlyList<MirBlock> Blocks)
{
    /// <summary>The most parameters a function takes: the calling convention passes each in a register of its own.</summary>
    public const int MostParameters = 6;
}
