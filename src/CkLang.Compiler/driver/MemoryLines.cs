namespace CkLang.Compiler.Driver;

/// <summary>
/// The rendering of a <see cref="MemoryMap"/> a compiler test checks: one line for each entry, then a frame's call stack,
/// each actor, the stack and each total, the lines of <see cref="MemoryEntry.Text"/>, <see cref="MemoryChain.Text"/>,
/// <see cref="MemoryActor.Text"/>, <see cref="MemoryStack.Text"/> and <see cref="MemoryMap.Totals"/>. `MemoryTable` in
/// the CLI renders the same map to people.
/// </summary>
public static class MemoryLines
{
    /// <summary>The lines of each map of <paramref name="maps"/>, with the stack's after the entries when <paramref name="withStack"/>.</summary>
    public static IEnumerable<string> Lines(IReadOnlyList<MemoryMap> maps, bool withStack)
    {
        foreach (var map in maps)
        {
            foreach (var entry in map.Entries)
            {
                yield return entry.Text;
                if (entry.Calls is { } calls)
                {
                    yield return calls.Text;
                }
            }

            if (withStack)
            {
                yield return map.Stack.Text;
            }

            foreach (var actor in map.Actors)
            {
                yield return actor.Text;
            }

            foreach (var total in map.Totals)
            {
                yield return total;
            }
        }
    }
}
