namespace CkLang.Compiler.Foundation;

/// <summary>
/// One source file: its path, its exact text, and the line starts that turn an offset into a line and a column. Its
/// <see cref="SourceMap"/> made it, and names each of its places by a <see cref="SourceId"/>.
/// </summary>
public sealed class SourceText
{
    private const char LineBreak = '\n';
    private const char CarriageReturn = '\r';

    private readonly SourceMap _map;
    private readonly int[] _lineStarts;

    private readonly string? _shown;

    internal SourceText(SourceMap map, int order, string path, string text, string? shown, IReadOnlyList<string> folders)
    {
        Folders = folders;
        _map = map;
        Order = order;
        Path = path;
        _shown = shown;
        Text = text;
        _lineStarts = LineStarts(text);
    }

    /// <summary>The offset of each line's first character: 0, and one past every line break.</summary>
    private static int[] LineStarts(string text)
    {
        var starts = new List<int> { 0 };
        var at = text.IndexOf(LineBreak);
        while (at >= 0)
        {
            starts.Add(at + 1);
            at = text.IndexOf(LineBreak, at + 1);
        }

        return [.. starts];
    }

    /// <summary>Where the file stands among the files of its map, in the order they were read: the order diagnostics sort by.</summary>
    public int Order { get; }

    /// <summary>
    /// The folders between the root of the tree it was read from and the file, outermost first: `Game`, `Net` of
    /// `Game/Net/Bla.ck`. None for a file directly in its root, and for one read alone.
    /// </summary>
    public IReadOnlyList<string> Folders { get; }

    /// <summary>The file's identity: where it was read from.</summary>
    public string Path { get; }

    /// <summary>
    /// How a diagnostic, a printed tree or a log names the file: <see cref="Path"/>, unless its tree gave it a name of
    /// its own, as the stdlib's tree gives `stdlib/Crash.ck`.
    /// </summary>
    public string Shown => _shown ?? Path;

    public string Text { get; }

    /// <summary>The id of <paramref name="span"/> in this file.</summary>
    public SourceId Place(TextSpan span) => _map.Place(this, span);

    public string Slice(TextSpan span) => Text.Substring(span.Start, span.Length);

    /// <summary>The 1-based line and column of an offset.</summary>
    public (int Line, int Column) Position(int offset)
    {
        var index = Array.BinarySearch(_lineStarts, offset);
        var line = index >= 0 ? index : ~index - 1;
        return (line + 1, offset - _lineStarts[line] + 1);
    }

    /// <summary>
    /// The offset of the 1-based <paramref name="line"/> and <paramref name="column"/>, the column at most one past the
    /// line's last character; null for a place the file does not hold.
    /// </summary>
    public int? Offset(int line, int column)
    {
        if (line < 1 || line > _lineStarts.Length || column < 1)
        {
            return null;
        }

        if (column > Line(line).Length + 1)
        {
            return null;
        }

        return _lineStarts[line - 1] + column - 1;
    }

    /// <summary>
    /// `Main.ck:4:9`: the file's name, without the folders around it, and the line and column of
    /// <paramref name="offset"/>. A file with a name of its own keeps it whole: `stdlib/Crash.ck:3:4`.
    /// </summary>
    public string At(int offset)
    {
        var (line, column) = Position(offset);
        return $"{_shown ?? System.IO.Path.GetFileName(Path)}:{line}:{column}";
    }

    /// <summary>The text of a 1-based line, without its line break.</summary>
    public string Line(int line)
    {
        var start = _lineStarts[line - 1];
        var end = line < _lineStarts.Length ? _lineStarts[line] : Text.Length;
        return Text[start..end].TrimEnd(LineBreak, CarriageReturn);
    }
}
