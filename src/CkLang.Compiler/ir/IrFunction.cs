using CkLang.Compiler.Layout;

namespace CkLang.Compiler.Ir;

/// <summary>A function: its symbol, the region its slots live in, and its blocks, the first being the entry.</summary>
public sealed record IrFunction(string Symbol, RegionLayout Region, IReadOnlyList<IrBlock> Blocks);
