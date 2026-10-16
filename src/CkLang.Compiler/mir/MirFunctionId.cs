namespace CkLang.Compiler.Mir;

/// <summary>A function of the program that names it: function i is the program's <c>Functions[i]</c>.</summary>
public readonly record struct MirFunctionId(int Index);
