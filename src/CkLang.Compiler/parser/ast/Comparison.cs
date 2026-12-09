using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`q - p <= 18`: two sizes and the comparison between them, written as the punctuation tokens of its glyph.</summary>
public sealed class Comparison(SourceText file, ArgumentRef left, IReadOnlyList<Token> glyph, ArgumentRef right) : Node(file)
{
    public ArgumentRef Left { get; } = left;

    public IReadOnlyList<Token> Glyph { get; } = glyph;

    /// <summary>The comparison its tokens spell, as `<=`.</summary>
    public string Written => string.Concat(Glyph.Select(token => token.Text));

    public ArgumentRef Right { get; } = right;

    public override IEnumerable<object?> Parts() => [Left, .. Glyph, Right];
}
