using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// One slot of a function, in a register or in memory for the whole function: its slot; its source; its label in a
/// report, its function's label and its own name, as `main_total`, for a local the source names, or null for a
/// temporary; whether a temporary is <see cref="Lowered"/>; its type as the source writes it, which the frame table
/// prints; the id of its type in the program's type table; and the bytes its slot takes. A named local's source is the
/// name its declaration writes. A temporary's source is the work it holds a value of, or, when it is lowered, the node
/// it was lowered from, for one a lowering made with no work of its own. Only a word the lowering into LIR adds, an
/// address or a mask, has no type in the table.
/// </summary>
public sealed record IrLocal(IrSlot Slot, SourceId Source, string? Label, bool Lowered, string Written, TypeId? Type, int Bytes)
{
    /// <summary>Whether the source names the local: a temporary has no label.</summary>
    public bool Named => Label is not null;
}
