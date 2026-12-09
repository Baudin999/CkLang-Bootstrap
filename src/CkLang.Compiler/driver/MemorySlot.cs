using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Driver;

/// <summary>
/// A slot of an entry: what it is, its name and type as the source writes them, its offset from the start of the entry
/// and the bytes it takes. A list's items list the offset of each element slot in <see cref="Elements"/>, each one
/// stride long; every other slot lists none. <see cref="Holds"/> is the record, data type or list the slot holds, a key
/// of <see cref="MemoryMap.Types"/>, or null for a scalar.
/// </summary>
public sealed record MemorySlot(MemorySlotKind Kind, string Name, string Type, int Offset, int Size, IReadOnlyList<int> Elements, TypeId? Holds)
{
    /// <summary>
    /// Whether the slot lies in the bytes of its entry. A local in a register takes none, and a parameter its caller
    /// passes on the stack lies in the incoming area, past the frame, so its offset is no offset of the entry.
    /// </summary>
    public bool InEntry => Kind is not (MemorySlotKind.Register or MemorySlotKind.Incoming or MemorySlotKind.IncomingRegister);
}
