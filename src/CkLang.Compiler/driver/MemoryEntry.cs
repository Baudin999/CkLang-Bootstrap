namespace CkLang.Compiler.Driver;

/// <summary>
/// One entry of the memory report: a type, a local or a function's frame, by the label the report gives it, with its
/// size, its alignment and its parts in order. <see cref="Text"/> is the line a compiler test checks, and
/// <see cref="Written"/> the type a local is written as, which the table `ckc memory` prints names.
/// </summary>
public sealed record MemoryEntry(MemoryEntryKind Kind, string Label, int Size, int Alignment, IReadOnlyList<MemoryPart> Parts, string Text, string Written);
