using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// A slot the source names no local for, in a register or in memory for the whole function: its slot; its source, the
/// work it holds a value of, or, when it is <see cref="Lowered"/>, the node it was lowered from, for a temporary a MIR
/// pass or the lowering into LIR made with no work of its own; its type as the frame table prints it; the id of its type
/// in the program's type table, or null for a word the lowering into LIR adds, an address or a mask; and the bytes its
/// slot takes.
/// </summary>
public sealed record IrTemporary(IrSlot Slot, SourceId Source, bool Lowered, string Written, TypeId? Type, int Bytes);
