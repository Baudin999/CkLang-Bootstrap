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
    /// <summary>
    /// <see cref="Types"/>, each keyed by the index of its id written as a number, as `9`: how a page that reads the map
    /// as JSON finds the type a slot holds.
    /// </summary>
    public IReadOnlyDictionary<string, MemoryEntry> TypesByIndex =>
        Types.ToDictionary(type => type.Key.Index.ToString(CultureInfo.InvariantCulture), type => type.Value);

    /// <summary>The bytes the Supervisor registers for the actors, every one's state and mailboxes.</summary>
    public long Registered => Actors.Sum(actor => (long)actor.Size);

    /// <summary>The program's whole memory: its stack and the memory registered for its actors.</summary>
    public long Whole => Stack.Bytes + Registered;

    /// <summary>
    /// The map of what the source declares at <paramref name="at"/>, each declaration's place resolved through
    /// <paramref name="sources"/>: the entries of the innermost declaration of a record, a data type, a function or a
    /// lambda that holds the place where <paramref name="at"/> starts, from its first character to the place just past
    /// its last: a variant inside its data type, a lambda inside its function, every instance of a generic one, and no
    /// actor. Its entries are none when no declaration holds the place, or there is no place.
    /// </summary>
    public MemoryMap DeclaredAt(SourceMap sources, SourcePlace? at)
    {
        if (at is not { } subject)
        {
            return this with { Entries = [], Actors = [] };
        }

        var offset = subject.Span.Start;
        var declared = new List<(MemoryEntry Entry, TextSpan Span)>();
        foreach (var entry in Entries)
        {
            if (entry.Declared is not { } id)
            {
                continue;
            }

            var place = sources.Resolve(id);
            if (place.File.Path != subject.File.Path)
            {
                continue;
            }

            if (offset < place.Span.Start || offset > place.Span.End)
            {
                continue;
            }

            declared.Add((entry, place.Span));
        }

        if (declared.Count == 0)
        {
            return this with { Entries = [], Actors = [] };
        }

        var innermost = declared.Min(each => each.Span.Length);
        var entries = declared.Where(each => each.Span.Length == innermost).Select(each => each.Entry).ToList();
        return this with { Entries = entries, Actors = [] };
    }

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
