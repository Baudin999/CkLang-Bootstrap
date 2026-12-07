namespace CkLang.Compiler.Ir;

/// <summary>
/// A whole program: its functions, the symbol of the one the crt's `ck_entry` calls, the stack it reserves for them, and
/// the objects of read-only static data its functions address.
/// </summary>
public sealed record IrProgram(IReadOnlyList<IrFunction> Functions, string EntrySymbol, IrStack Stack, IReadOnlyList<IrStatic> Statics);
