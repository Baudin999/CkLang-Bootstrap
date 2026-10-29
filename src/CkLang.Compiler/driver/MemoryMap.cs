using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The compiler's account of a program's memory, which `ckc memory` prints and draws: every entry the report lists, in
/// its order; every record, data type and list a slot of an entry holds, by its id in the program's type table, so a
/// reader can step into it; and the stack the program's functions build. Every size and offset in it is the layout
/// layer's answer or the frame the lowering into LIR lays out.
/// </summary>
public sealed record MemoryMap(IReadOnlyList<MemoryEntry> Entries, IReadOnlyDictionary<TypeId, MemoryEntry> Types, MemoryStack Stack);
