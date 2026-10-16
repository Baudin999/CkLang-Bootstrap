namespace CkLang.Compiler.Mir;

/// <summary>A local of the function that names it: local i is the function's <c>Locals[i]</c>.</summary>
public readonly record struct MirLocal(int Index);
