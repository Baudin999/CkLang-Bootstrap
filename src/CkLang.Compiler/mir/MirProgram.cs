namespace CkLang.Compiler.Mir;

/// <summary>A whole program in MIR: its functions, and the symbol of the one the program starts at.</summary>
public sealed record MirProgram(IReadOnlyList<MirFunction> Functions, string EntrySymbol);
