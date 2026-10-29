namespace CkLang.Compiler.Foundation;

/// <summary>What a <see cref="SourceId"/> names: a span of one file, and the text the source writes there.</summary>
public readonly record struct SourcePlace(SourceText File, TextSpan Span)
{
    public string Text => File.Slice(Span);
}
