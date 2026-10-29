using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// A function: its symbol, the frame its slots live in, the slots its parameters arrive in, in order, and its blocks,
/// the first being the entry.
/// </summary>
public sealed record IrFunction(string Symbol, IrFrame Frame, IReadOnlyList<IrSlot> Parameters, IReadOnlyList<IrBlock> Blocks, SourceId Source);
