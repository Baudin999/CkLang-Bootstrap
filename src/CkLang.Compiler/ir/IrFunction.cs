using CkLang.Compiler.Layout;

namespace CkLang.Compiler.Ir;

/// <summary>
/// A function: its symbol, the region its slots live in, its blocks, the first being the entry, and the slots of its
/// parameters, which a caller writes before it calls.
/// </summary>
public sealed record IrFunction(string Symbol, RegionLayout Region, IReadOnlyList<IrBlock> Blocks, IReadOnlyList<IrSlot> Parameters);
