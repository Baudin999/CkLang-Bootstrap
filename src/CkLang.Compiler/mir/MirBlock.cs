namespace CkLang.Compiler.Mir;

/// <summary>A basic block: straight-line statements, then exactly one terminator.</summary>
public sealed record MirBlock(IReadOnlyList<MirStatement> Statements, MirTerminator Terminator);
