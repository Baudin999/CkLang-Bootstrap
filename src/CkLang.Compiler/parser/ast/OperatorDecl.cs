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
    public Token? Trait => (Attributes.Find(Syntax.Trait)?.Type as NamedTypeRef)?.Name;

    /// <summary>
    /// Whether the result of an application can be the left operand of the next one, so that a chain of this operator
    /// reads left to right. It can when the declared result is a type the operands or the trait name: `R` of
    /// `Add&lt;A, B, R&gt;`, or `Bool` of `&amp;&amp;`, which takes Bool. A comparison yields `Bool` from two `T`, so its
    /// result is no operand of its own kind, and `a &lt; b &lt; c` is no chain.
    /// </summary>
    public bool Chains
    {
        get
        {
            if (Returns is not NamedTypeRef returned)
            {
                return true;
            }

            var operands = Parameters.Parameters.Select(parameter => parameter.Type).OfType<NamedTypeRef>().Select(type => type.Name.Text);
            var traitArguments = (Attributes.Find(Syntax.Trait)?.Type as NamedTypeRef)?.Arguments?.Arguments
                .Select(argument => argument.Type).OfType<NamedTypeRef>().Select(type => type.Name.Text) ?? [];
            return operands.Concat(traitArguments).Contains(returned.Name.Text);
        }
    }

    public override void Accept(IItemVisitor visitor) => visitor.VisitOperator(this);

    public override IEnumerable<object?> Parts() =>
        [Keyword, Fixity, .. GlyphTokens, Attributes, Parameters, Arrow, Returns, Body];
}
