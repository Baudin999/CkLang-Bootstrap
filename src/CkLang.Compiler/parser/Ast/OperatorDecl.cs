using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `operator infix + { precedence: 9, trait: Add&lt;A, B, R&gt; } (a: A, b: B) -> R = trait.add(a, b)`. The glyph is
/// its adjacent tokens, read before any operator glyph exists. An operator without a `trait:` has neither trait nor
/// method: its body is written out.
/// </summary>
public sealed class OperatorDecl(
    SourceText file,
    Token keyword,
    Token fixity,
    IReadOnlyList<Token> glyph,
    Token open,
    IReadOnlyList<NamedValue> attributes,
    Token close,
    ParameterList parameters,
    Token arrow,
    TypeRef returns,
    Token equalsSign,
    Node body) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Fixity { get; } = fixity;

    /// <summary>The glyph's tokens; the first is the one a diagnostic points at.</summary>
    public IReadOnlyList<Token> GlyphTokens { get; } = glyph;

    public Token Open { get; } = open;

    public IReadOnlyList<NamedValue> Attributes { get; } = attributes;

    public Token Close { get; } = close;

    public ParameterList Parameters { get; } = parameters;

    public Token Arrow { get; } = arrow;

    public TypeRef Returns { get; } = returns;

    public Token EqualsSign { get; } = equalsSign;

    /// <summary>A <see cref="CallBody"/> on the trait witness, or a <see cref="ConditionalBody"/>.</summary>
    public Node Body { get; } = body;

    public string Glyph => string.Concat(GlyphTokens.Select(token => token.Text));

    public bool Infix => Fixity.Is(Syntax.Infix);

    public Token? Precedence => Attributes.FirstOrDefault(attribute => attribute.Name.Is(Syntax.Precedence))?.Value;

    /// <summary>The trait the `trait:` attribute names, or null.</summary>
    public Token? Trait => Attributes.FirstOrDefault(attribute => attribute.Name.Is(Syntax.Trait))?.Type?.Name;

    /// <summary>The method of the body `trait.method(…)`, or null when the body is written out.</summary>
    public Token? Method => Body is CallBody call && call.Receiver.Is(Syntax.Trait) ? call.Method : null;

    public override IEnumerable<object?> Parts() =>
        [Keyword, Fixity, .. GlyphTokens, Open, .. Attributes, Close, Parameters, Arrow, Returns, EqualsSign, Body];
}
