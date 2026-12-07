namespace CkLang.Compiler.Mir;

/// <summary>A static object of the program that names it: object i is the program's <c>Statics[i]</c>.</summary>
public readonly record struct MirStaticId(int Index);
