namespace CkLang.Compiler.Mir;

/// <summary>A whole program in MIR: its functions, function i being <c>Functions[i]</c>, and the one the program starts at.</summary>
public sealed record MirProgram(IReadOnlyList<MirFunction> Functions, MirFunctionId Entry);
