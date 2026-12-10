using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Driver;

/// <summary>
/// A directory of source files, read from disk or given in memory: its name and the text of each file in it, named by
/// its path from the directory, as `Game/Net/Bla.ck`.
/// The stdlib and a project read their files through one, so a compiler test needs no disk. Each file it reads is added
/// to its <see cref="Map"/>.
/// </summary>
public sealed class SourceTree
{
    private static readonly string[] SourceExtensions = [".ck", ".ckh"];

    /// <summary>What joins the folders of a file's name, and the file after them: `Game/Net/Bla.ck`.</summary>
    public const char FolderSeparator = '/';

    private readonly IReadOnlyDictionary<string, string> _files;

    private SourceTree(string root, string name, IReadOnlyDictionary<string, string> files, SourceMap map, string? shownAs)
    {
        Root = root;
        Name = name;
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

    /// <summary>
    /// The name of the directory itself, its last folder, as `orbit` names `../orbit/`, and `.` read in it; the last
    /// part of the name a tree in memory goes by.
    /// </summary>
    public string Name { get; }

    /// <summary>The map every file read from this tree is added to, in the order it is read.</summary>
    public SourceMap Map { get; }

    /// <summary>Every file, in the ordinal order of the names.</summary>
    public IEnumerable<SourceText> Files => _files.Keys.Order(StringComparer.Ordinal).Select(name => Text(name, _files[name]));

    /// <summary>
    /// Every `.ck` and `.ckh` file in <paramref name="directory"/>, or null when it is no directory: directly in it, or
    /// in its folders too when <paramref name="depth"/> says so. Each is named by its path from the directory, its
    /// folders joined by `/`, as `Game/Net/Bla.ck`, and shown by <paramref name="shownAs"/> and that name when that is
    /// given, and else by its path. A relative <paramref name="directory"/> is read from <paramref name="within"/>, and
    /// every path the tree names starts with it as it is written, so the compile reads the same wherever it is read
    /// from.
    /// </summary>
    public static SourceTree? Disk(string directory, string within, SourceMap map, SearchOption depth, string? shownAs = null)
    {
        var read = Path.GetFullPath(directory, within);
        if (!Directory.Exists(read))
        {
            return null;
        }

        var files = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var path in Directory.GetFiles(read, "*", depth))
        {
            if (!SourceExtensions.Contains(Path.GetExtension(path), StringComparer.Ordinal))
            {
                continue;
            }

            var name = Path.GetRelativePath(read, path).Replace(Path.DirectorySeparatorChar, FolderSeparator);
            files.Add(name, File.ReadAllText(path));
        }

        var named = Path.GetFileName(Path.TrimEndingDirectorySeparator(read));
        return new(directory, named, files, map, shownAs);
    }

    /// <summary>A tree of the files given, each by its name and its text.</summary>
    public static SourceTree Memory(string root, IReadOnlyDictionary<string, string> files, SourceMap map) =>
        new(root, Path.GetFileName(Path.TrimEndingDirectorySeparator(root)), files, map, null);

    /// <summary>This tree with each file of <paramref name="overrides"/> added, or in place of the file of its name.</summary>
    public SourceTree With(IReadOnlyDictionary<string, string> overrides)
    {
        var files = new Dictionary<string, string>(_files, StringComparer.Ordinal);
        foreach (var (name, text) in overrides)
        {
            files[name] = text;
        }

        return new(Root, Name, files, Map, _shownAs);
    }

    /// <summary>Whether the tree has a file named <paramref name="name"/>.</summary>
    public bool Holds(string name) => _files.ContainsKey(name);

    /// <summary>The file named <paramref name="name"/>, or null when the tree has none.</summary>
    public SourceText? Read(string name) =>
        _files.TryGetValue(name, out var text) ? Text(name, text) : null;

    /// <summary>The file named <paramref name="name"/>, which stands in the folders its name writes before it.</summary>
    private SourceText Text(string name, string text)
    {
        var shown = _shownAs is null ? null : $"{_shownAs}{FolderSeparator}{name}";
        var folders = name.Split(FolderSeparator)[..^1];
        return Map.Add(PathOf(Root, name), text, shown, folders);
    }

    /// <summary>The path of the file named <paramref name="name"/> in the tree whose root is <paramref name="root"/>: its identity in the map.</summary>
    public static string PathOf(string root, string name) => Path.Combine(root, name);
}
