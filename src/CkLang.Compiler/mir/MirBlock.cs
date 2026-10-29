using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>A basic block: straight-line statements, then exactly one terminator, and the place in the source it starts the work of.</summary>
public sealed record MirBlock(IReadOnlyList<MirStatement> Statements, MirTerminator Terminator, SourceId Source);
