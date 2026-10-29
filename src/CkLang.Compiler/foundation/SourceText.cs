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

    internal SourceText(SourceMap map, int order, string path, string text)
    {
        _map = map;
        Order = order;
        Path = path;
        Text = text;
        _lineStarts = [0, .. text.Select((c, i) => (c, i)).Where(p => p.c == LineBreak).Select(p => p.i + 1)];
    }

    /// <summary>Where the file stands among the files of its map, in the order they were read: the order diagnostics sort by.</summary>
    public int Order { get; }

    public string Path { get; }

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

    /// <summary>The text of a 1-based line, without its line break.</summary>
    public string Line(int line)
    {
        var start = _lineStarts[line - 1];
        var end = line < _lineStarts.Length ? _lineStarts[line] : Text.Length;
        return Text[start..end].TrimEnd(LineBreak, CarriageReturn);
    }
}
