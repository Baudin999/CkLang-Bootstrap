using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Driver;

/// <summary>
/// A directory of source files, read from disk or given in memory: its name and the text of each file directly in it.
/// The stdlib and a project read their files through one, so a compiler test needs no disk. Each file it reads is added
/// to its <see cref="Map"/>.
/// </summary>
public sealed class SourceTree
{
    private static readonly string[] SourceExtensions = [".ck", ".ckh"];

    private readonly IReadOnlyDictionary<string, string> _files;

    private SourceTree(string root, IReadOnlyDictionary<string, string> files, SourceMap map, string? shownAs)
    {
        Root = root;
        _files = files;
        Map = map;
        _shownAs = shownAs;
    }

    private readonly string? _shownAs;

    /// <summary>
    /// The directory, or the name a tree in memory goes by; every file's path starts with it. It is the file's
    /// identity, whatever name the tree shows the file by.
    /// </summary>
    public string Root { get; }

    /// <summary>The map every file read from this tree is added to, in the order it is read.</summary>
    public SourceMap Map { get; }

    /// <summary>Every file, in the ordinal order of the names.</summary>
    public IEnumerable<SourceText> Files => _files.Keys.Order(StringComparer.Ordinal).Select(name => Text(name, _files[name]));

    /// <summary>
    /// Every `.ck` and `.ckh` file directly in <paramref name="directory"/>, or null when it is no directory. Each is
    /// shown by <paramref name="shownAs"/> and its name when that is given, and else by its path.
    /// </summary>
    public static SourceTree? Disk(string directory, SourceMap map, string? shownAs = null) =>
        Directory.Exists(directory)
            ? new(directory, Directory.GetFiles(directory)
                .Where(path => SourceExtensions.Contains(Path.GetExtension(path), StringComparer.Ordinal))
                .ToDictionary(path => Path.GetFileName(path), File.ReadAllText, StringComparer.Ordinal), map, shownAs)
            : null;

    /// <summary>A tree of the files given, each by its name and its text.</summary>
    public static SourceTree Memory(string root, IReadOnlyDictionary<string, string> files, SourceMap map) => new(root, files, map, null);

    /// <summary>This tree with each file of <paramref name="overrides"/> added, or in place of the file of its name.</summary>
    public SourceTree With(IReadOnlyDictionary<string, string> overrides)
    {
        var files = new Dictionary<string, string>(_files, StringComparer.Ordinal);
        foreach (var (name, text) in overrides)
        {
            files[name] = text;
        }

        return new(Root, files, Map, _shownAs);
    }

    /// <summary>Whether the tree has a file named <paramref name="name"/>.</summary>
    public bool Holds(string name) => _files.ContainsKey(name);

    /// <summary>The file named <paramref name="name"/>, or null when the tree has none.</summary>
    public SourceText? Read(string name) =>
        _files.TryGetValue(name, out var text) ? Text(name, text) : null;

    private SourceText Text(string name, string text) =>
        Map.Add(Path.Combine(Root, name), text, _shownAs is null ? null : $"{_shownAs}/{name}");
}
