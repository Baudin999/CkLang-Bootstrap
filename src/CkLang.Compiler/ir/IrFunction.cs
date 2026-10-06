using CkLang.Compiler.Layout;

namespace CkLang.Compiler.Ir;

/// <summary>
/// A function: its symbol, the region its slots live in, its blocks, the first being the entry, and the place of each
/// parameter: a slot of its region for a scalar, which a caller writes before it calls, or the caller's place a record
/// or list binds to.
/// </summary>
public sealed record IrFunction(string Symbol, RegionLayout Region, IReadOnlyList<IrBlock> Blocks, IReadOnlyList<IrPlace> Parameters);
