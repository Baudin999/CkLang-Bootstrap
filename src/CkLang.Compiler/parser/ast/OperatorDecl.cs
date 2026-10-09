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
    AttributeBlock attributes,
    ParameterList parameters,
    Token arrow,
    TypeRef returns,
    FnBody body) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Fixity { get; } = fixity;

    /// <summary>The glyph's tokens; the first is the one a diagnostic points at.</summary>
    public IReadOnlyList<Token> GlyphTokens { get; } = glyph;

    public AttributeBlock Attributes { get; } = attributes;

    public ParameterList Parameters { get; } = parameters;

    public Token Arrow { get; } = arrow;

    public TypeRef Returns { get; } = returns;

    public FnBody Body { get; } = body;

    public string Glyph => string.Concat(GlyphTokens.Select(token => token.Text));

    public bool Infix => Fixity.Is(Syntax.Infix);

    public Token? Precedence => Attributes.Find(Syntax.Precedence)?.Word;

    /// <summary>The trait the `trait:` attribute names, or null.</summary>
    public Token? Trait => Attributes.Find(Syntax.Trait)?.Type?.Name;

    /// <summary>The method of the body `trait.method(…)`, or null when the body is written out.</summary>
    public Token? Method =>
        Body.Tail is CallExpression { Callee: FieldExpression { Target: NameExpression witness } method } && witness.Name.Is(Syntax.Trait)
            ? method.Name
            : null;

    /// <summary>The condition and branches of a body written out as an `if`, as `if a { b } else { false }`, or null.</summary>
    public Choice? Choice => Body is { Statements.Count: 0, Tail: IfExpression conditional } ? conditional.Choice : null;

    public override void Accept(IItemVisitor visitor) => visitor.VisitOperator(this);

    public override IEnumerable<object?> Parts() =>
        [Keyword, Fixity, .. GlyphTokens, Attributes, Parameters, Arrow, Returns, Body];
}
