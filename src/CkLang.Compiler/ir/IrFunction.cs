using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// A function: its symbol, the frame its slots live in, the slots its parameters that travel in the argument registers
/// arrive in, slot i from register i, and its blocks, the first being the entry. Its parameters past the registers
/// arrive on the stack, at the homes <see cref="IrFrame.Passed"/> gives them.
/// </summary>
public sealed record IrFunction(string Symbol, IrFrame Frame, IReadOnlyList<IrSlot> InRegisters, IReadOnlyList<IrBlock> Blocks, SourceId Source);
