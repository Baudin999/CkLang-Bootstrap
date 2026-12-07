using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// A local the source names, in a register or in memory for the whole function: its slot; the local, by the source id
/// of the name its declaration writes; its label in a report, its function's label and its own name, as `main_total`;
/// its type as the source writes it, which the frame table prints; the id of its type in the program's type table; and
/// the bytes its slot takes.
/// </summary>
public sealed record IrLocal(IrSlot Slot, SourceId Local, string Label, string Written, TypeId Type, int Bytes);
