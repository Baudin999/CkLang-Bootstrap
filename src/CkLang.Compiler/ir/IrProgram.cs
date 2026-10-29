namespace CkLang.Compiler.Ir;

/// <summary>A whole program: its functions, the symbol of the one the crt's `ck_entry` calls, and the stack it reserves for them.</summary>
public sealed record IrProgram(IReadOnlyList<IrFunction> Functions, string EntrySymbol, IrStack Stack);
