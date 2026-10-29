namespace CkLang.Compiler.Driver;

/// <summary>
/// One part of an entry: the text the report prints for it, or null for a slot the line does not name, such as a data
/// type's payload; and the slot it is, or null for a note such as a list's stride or a tail padding.
/// </summary>
public sealed record MemoryPart(string? Text, MemorySlot? Slot);
