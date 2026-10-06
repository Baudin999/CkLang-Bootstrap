namespace CkLang.Compiler.Ir;

/// <summary>
/// One value in the region of the function whose symbol is <see cref="Function"/>: slot i lies where that region's
/// layout puts slot i. Every slot names its function, so a caller names a callee's parameter slots, and a
/// specialization a caller's place, the way a function names its own.
/// </summary>
public readonly record struct IrSlot(int Index, string Function);
