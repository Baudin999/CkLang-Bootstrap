using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// A function in MIR: where the source declares it, its locals, local i being <c>Locals[i]</c>, the locals its
/// parameters arrive in, in order, a closure among them before closure conversion spreads it, and its basic blocks, block i being <c>Blocks[i]</c> and block 0 the entry.
/// <see cref="Source"/> is the declaration, the function's or the lambda's. <see cref="Levels"/> is the N of its
/// `rec&lt;N&gt;`, the most levels of it that run at once, or null for a function that does not recurse.
/// <see cref="Returns"/> is the type of the word it returns, its declared result, or null for a function that returns
/// none, its value stored in bytes written through the pointer its caller passes.
/// </summary>
public sealed record MirFunction(MirFunctionName Name, IReadOnlyList<MirLocalDeclaration> Locals, IReadOnlyList<MirLocal> Parameters,
    IReadOnlyList<MirBlock> Blocks, SourceId Source, long? Levels, TypeId? Returns);
