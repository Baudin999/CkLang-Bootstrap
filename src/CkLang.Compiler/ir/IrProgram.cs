namespace CkLang.Compiler.Ir;

/// <summary>A whole program: its functions, and the symbol of the one the crt's `ck_entry` calls.</summary>
public sealed record IrProgram(IReadOnlyList<IrFunction> Functions, string EntrySymbol);
