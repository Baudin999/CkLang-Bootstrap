namespace CkLang.Compiler.Ir;

/// <summary>A function: its symbol, how many slots its frame holds, and its blocks, the first being the entry.</summary>
public sealed record IrFunction(string Symbol, int SlotCount, IReadOnlyList<IrBlock> Blocks);
