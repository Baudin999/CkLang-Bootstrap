using CkLang.Compiler.Foundation;
using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The compiler's account of a program's memory, which `ckc memory` prints and draws: every entry the report lists, in
/// its order; every record, data type and list a slot of an entry holds, by its id in the program's type table, so a
/// reader can step into it; the stack the program's functions build; and each actor the config lists, which the
/// Supervisor holds in registered memory. Every size and offset in it is the layout layer's answer or the frame the
/// lowering into LIR lays out.
/// </summary>
public sealed record MemoryMap(IReadOnlyList<MemoryEntry> Entries, IReadOnlyDictionary<TypeId, MemoryEntry> Types, MemoryStack Stack,
    IReadOnlyList<MemoryActor> Actors)
{
    /// <summary>The bytes the Supervisor registers for the actors, every one's state and mailboxes.</summary>
    public long Registered => Actors.Sum(actor => (long)actor.Size);

    /// <summary>The program's whole memory: its stack and the memory registered for its actors.</summary>
    public long Whole => Stack.Bytes + Registered;

    /// <summary>
    /// The lines `ckc memory` prints after the stack's when the program has actors: what the Supervisor registers, actor
    /// by actor, then the whole memory, as `registered  64 B   actor Counter 64` and `memory    319 B   stack 255,
    /// registered 64`.
    /// </summary>
    public IReadOnlyList<string> Totals
    {
        get
        {
            if (Actors.Count == 0)
            {
                return [];
            }

            var actors = string.Join(", ", Actors.Select(actor => string.Create(CultureInfo.InvariantCulture, $"{actor.Label} {actor.Size}")));
            return [string.Create(CultureInfo.InvariantCulture, $"registered  {Registered} B   {actors}"),
                string.Create(CultureInfo.InvariantCulture, $"memory    {Whole} B   stack {Stack.Bytes}, registered {Registered}")];
        }
    }
}
