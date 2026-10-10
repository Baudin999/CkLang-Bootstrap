using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>One effect of a row, the name `Clock` or the path `console::Terminal`, names alone, and the comma after it.</summary>
public sealed class RowEntry(SourceText file, IReadOnlyList<EffectSegment> segments, Token? comma) : Node(file), ISeparated
{
    public IReadOnlyList<EffectSegment> Segments { get; } = segments;

    public Token? Comma { get; } = comma;

    /// <summary>The span of the effect's names, without the comma.</summary>
    public TextSpan Named => TextSpan.Cover(Segments[0].Span, Segments[^1].Span);

    public override IEnumerable<object?> Parts() => [.. Segments, Comma];
}
