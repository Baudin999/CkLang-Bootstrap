using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// A local the source names that lives in memory for the whole function: its slot, whose home the frame gives; the
/// local, by the source id of the name its declaration writes; its type, and that type as the source writes it, a
/// label for printing alone; and the bytes its home takes.
/// </summary>
public sealed record IrHome(IrSlot Slot, SourceId Local, TypeId Type, string Written, int Bytes);
