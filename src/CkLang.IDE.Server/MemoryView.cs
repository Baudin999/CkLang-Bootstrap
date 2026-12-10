using CkLang.Compiler.Driver;

namespace CkLang.IDE.Server;

/// <summary>
/// What the side bar shows for a place in the source: the entries of the record, data type or function it names, a
/// frame with its call stack, as <see cref="CheckedProject.MemoryAt"/> lays them out, and every type a slot of theirs
/// holds, keyed by the index of its id, as `ckc memory --html` keys them, so a reader steps into it; or, when there is
/// none, <see cref="Note"/>, why, and the diagnostics that say more.
/// </summary>
public sealed record MemoryView(IReadOnlyList<MemoryEntry> Entries, IReadOnlyDictionary<string, MemoryEntry> Types, string Note,
    IReadOnlyList<DiagnosticView> Diagnostics)
{
    /// <summary>No entry, and why, with the diagnostics that say more.</summary>
    public static MemoryView Without(string note, IReadOnlyList<DiagnosticView>? diagnostics = null) =>
        new([], new Dictionary<string, MemoryEntry>(), note, diagnostics ?? []);
}
