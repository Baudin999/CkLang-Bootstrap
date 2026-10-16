using CkLang.Compiler.Layout;

namespace CkLang.Compiler.Ir;

/// <summary>A function: its symbol, the frame its slots live in, and its blocks, the first being the entry.</summary>
public sealed record IrFunction(string Symbol, FrameLayout Frame, IReadOnlyList<IrBlock> Blocks);
