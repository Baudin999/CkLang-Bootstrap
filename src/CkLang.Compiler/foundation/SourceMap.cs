namespace CkLang.Compiler.Foundation;

/// <summary>
/// The places of every source file a run of the compiler reads, each file in the order it was read. Each place a node
/// or a diagnostic names has one <see cref="SourceId"/>: the same span of the same file answers the same id. One map
/// serves every compile of a run, so a stdlib parsed once names its places for each of them. A compile that must not
/// outlive itself in that map reads its files into a <see cref="Layer"/> over it, which holds them and their places
/// and is dropped with the compile. The map's own places count up from 1 and a layer's count down from -1, so the
/// default id names no place, a node that was never given one cannot resolve, and a place the map adds while a layer
/// lives never takes an id the layer gave.
/// </summary>
public sealed class SourceMap
{
    private readonly List<SourcePlace> _places = [];
    private readonly Dictionary<SourcePlace, SourceId> _ids = [];

    /// <summary>The map this one is a layer over; null for the map of a run.</summary>
    private readonly SourceMap? _under;

    /// <summary>
    /// Guards every read and write of the map: the stdlib compiled once is read by many compiles at once, each on its
    /// own thread, and each adds the places of the stdlib it names to the one map the stdlib's ids name.
    /// </summary>
    private readonly Lock _lock = new();

    /// <summary>How many files the map of the run and every layer over it have read: the order of the next.</summary>
    private int _files;

    /// <summary>The map of a run.</summary>
    public SourceMap()
    {
    }

    private SourceMap(SourceMap under)
    {
        _under = under;
    }

    /// <summary>
    /// The map a compile over this one reads its files into, which holds their places and resolves every id of this
    /// one too. Over the map of a run it is a new layer, which goes with the compile and leaves the map only what it
    /// held. A layer answers itself: a compile over it lives in the compile that owns it, and goes with that one.
    /// </summary>
    public SourceMap Layer()
    {
        if (_under is not null)
        {
            return this;
        }

        return new SourceMap(this);
    }

    /// <summary>
    /// The file at <paramref name="path"/> with the text <paramref name="text"/>, the next in the order of the map. It is
    /// shown by <paramref name="shown"/> when that is given, and else by its path. It stands in
    /// <paramref name="folders"/>, the folders between its tree's root and it, outermost first; in none when not given.
    /// </summary>
    public SourceText Add(string path, string text, string? shown = null, IReadOnlyList<string>? folders = null)
    {
        var run = _under ?? this;
        int order;
        lock (run._lock)
        {
            order = run._files++;
        }

        return new(this, order, path, text, shown, folders ?? []);
    }

    /// <summary>The id of <paramref name="span"/> in <paramref name="file"/>, a file of this map.</summary>
    internal SourceId Place(SourceText file, TextSpan span)
    {
        var place = new SourcePlace(file, span);
        lock (_lock)
        {
            if (_ids.TryGetValue(place, out var id))
            {
                return id;
            }

            _places.Add(place);
            var count = _places.Count;
            id = _under is null ? new SourceId(count) : new SourceId(-count);
            _ids[place] = id;
            return id;
        }
    }

    /// <summary>Whether <paramref name="id"/> names a place of this map, or of the map it is a layer over.</summary>
    public bool Holds(SourceId id)
    {
        if (Under(id) is { } under)
        {
            return under.Holds(id);
        }

        if (Own(id) is not { } index)
        {
            return false;
        }

        lock (_lock)
        {
            return index < _places.Count;
        }
    }

    /// <summary>The place <paramref name="id"/> names.</summary>
    public SourcePlace Resolve(SourceId id)
    {
        if (id.Index == 0)
        {
            throw new InvalidOperationException("a node was never given a source id");
        }

        if (Under(id) is { } under)
        {
            return under.Resolve(id);
        }

        if (Own(id) is not { } index)
        {
            throw new InvalidOperationException($"the source id {id.Index} names a place of a layer this map does not hold");
        }

        lock (_lock)
        {
            return _places[index];
        }
    }

    /// <summary>The map under this layer when <paramref name="id"/> is one of its ids; null when it is not, or this is no layer.</summary>
    private SourceMap? Under(SourceId id)
    {
        if (id.Index > 0)
        {
            return _under;
        }

        return null;
    }

    /// <summary>
    /// Where <paramref name="id"/> stands among the places this map gives ids to itself, from 0: an id above 0 in the
    /// map of a run and one below 0 in a layer; null for an id this map gives none of.
    /// </summary>
    private int? Own(SourceId id)
    {
        if (_under is null && id.Index > 0)
        {
            return id.Index - 1;
        }

        if (_under is not null && id.Index < 0)
        {
            return -id.Index - 1;
        }

        return null;
    }
}
