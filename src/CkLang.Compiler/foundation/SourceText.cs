namespace CkLang.Compiler.Foundation;

/// <summary>One source file: its path, its exact text, and the line starts that turn an offset into a line and a column.</summary>
public sealed class SourceText
{
    private const char LineBreak = '\n';
    private const char CarriageReturn = '\r';

    private readonly int[] _lineStarts;

    public SourceText(string path, string text)
    {
        Path = path;
        Text = text;
        _lineStarts = [0, .. text.Select((c, i) => (c, i)).Where(p => p.c == LineBreak).Select(p => p.i + 1)];
    }

    public string Path { get; }

    public string Text { get; }

    public static SourceText Load(string path) => new(path, File.ReadAllText(path));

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
