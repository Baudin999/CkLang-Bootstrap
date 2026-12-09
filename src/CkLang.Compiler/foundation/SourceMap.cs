namespace CkLang.Compiler.Foundation;

/// <summary>
/// The places of every source file a run of the compiler reads, each file in the order it was read. Each place a node
/// or a diagnostic names has one <see cref="SourceId"/>: the same span of the same file answers the same id. One map
/// serves every compile of a run, so a stdlib parsed once names its places for each of them. Ids count from 1, so the
/// default id names no place, and a node that was never given one cannot resolve.
/// </summary>
public sealed class SourceMap
{
    private readonly List<SourcePlace> _places = [];
    private readonly Dictionary<SourcePlace, SourceId> _ids = [];

    /// <summary>
    /// Guards every read and write of the map: the stdlib compiled once is read by many compiles at once, each on its
    /// own thread, and each adds its files and places to the one map the stdlib's ids name.
    /// </summary>
    private readonly Lock _lock = new();
    private int _files;

    /// <summary>
    /// The file at <paramref name="path"/> with the text <paramref name="text"/>, the next in the order of the map. It is
    /// shown by <paramref name="shown"/> when that is given, and else by its path. It stands in
    /// <paramref name="folders"/>, the folders between its tree's root and it, outermost first; in none when not given.
    /// </summary>
    public SourceText Add(string path, string text, string? shown = null, IReadOnlyList<string>? folders = null)
    {
        int order;
        lock (_lock)
        {
            order = _files++;
        }

        return new(this, order, path, text, shown, folders ?? []);
    }

    /// <summary>The file at <paramref name="path"/>, read from disk.</summary>
    public SourceText Load(string path) => Add(path, File.ReadAllText(path));

    /// <summary>The id of <paramref name="span"/> in <paramref name="file"/>, a file of this map.</summary>
    internal SourceId Place(SourceText file, TextSpan span)
    {
        var place = new SourcePlace(file, span);
        lock (_lock)
        {
            if (!_ids.TryGetValue(place, out var id))
            {
                _places.Add(place);
                id = _ids[place] = new SourceId(_places.Count);
            }

            return id;
        }
    }

    /// <summary>Whether <paramref name="id"/> names a place of this map.</summary>
    public bool Holds(SourceId id)
    {
        lock (_lock)
        {
            return id.Index > 0 && id.Index <= _places.Count;
        }
    }

    /// <summary>The place <paramref name="id"/> names.</summary>
    public SourcePlace Resolve(SourceId id)
    {
        if (id.Index <= 0)
        {
            throw new InvalidOperationException("a node was never given a source id");
        }

        lock (_lock)
        {
            return _places[id.Index - 1];
        }
    }
}
