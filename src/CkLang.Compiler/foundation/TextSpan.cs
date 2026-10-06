namespace CkLang.Compiler.Foundation;

/// <summary>A half-open range of character offsets into one <see cref="SourceText"/>.</summary>
public readonly record struct TextSpan(int Start, int End)
{
    public int Length => End - Start;

    public static TextSpan Cover(TextSpan first, TextSpan last) => new(first.Start, last.End);
}
