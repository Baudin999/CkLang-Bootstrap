using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Driver;

/// <summary>
/// One entry of the memory report: a type, a local or a function's frame, by the label the report gives it, with its
/// size, its alignment and its parts in order. <see cref="Text"/> is the line a compiler test checks, and
/// <see cref="Written"/> the type a local is written as, which the table `ckc memory` prints names.
/// </summary>
public sealed record MemoryEntry(MemoryEntryKind Kind, string Label, int Size, int Alignment, IReadOnlyList<MemoryPart> Parts, string Text, string Written)
{
    /// <summary>
    /// Where the source declares the record, the data type, the function or the lambda the entry lays out, its whole
    /// declaration, so a reader finds the entry from a place in the source; null for every other entry, a type no
    /// declaration of the program names among them, as a list.
    /// </summary>
    public SourceId? Declared { get; init; }

    /// <summary>
    /// The call stack of the function whose frame the entry lays out: the deepest chain of calls down from a call of
    /// it. Null for every other entry, and for a lambda that reenters a recursion, whose calls count in the chain of
    /// that recursion's run.
    /// </summary>
    public MemoryChain? Calls { get; init; }
}
