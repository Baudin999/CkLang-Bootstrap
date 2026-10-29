namespace CkLang.Compiler.Driver;

/// <summary>One part of an entry: the text the report prints for it, and the slot it is, or null for a note such as a list's stride or a tail padding.</summary>
public sealed record MemoryPart(string Text, MemorySlot? Slot);
