namespace CkLang.Compiler.Mir;

/// <summary>A basic block of the function that names it: block i is the function's <c>Blocks[i]</c>.</summary>
public readonly record struct MirBlockId(int Index);
