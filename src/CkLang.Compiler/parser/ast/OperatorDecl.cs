using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `operator infix + { precedence: 9, trait: Add&lt;A, B, R&gt; } (a: A, b: B) -> R = trait.add(a, b)`. The glyph is
/// its adjacent tokens, read before any operator glyph exists, or one word, as `rem`. An operator without a `trait:` has neither trait nor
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

    /// <summary>The trait the `trait:` attribute names, with its type arguments, or null.</summary>
    public NamedTypeRef? TraitType => Attributes.Find(Syntax.Trait)?.Type as NamedTypeRef;

    /// <summary>The trait the `trait:` attribute names, or null.</summary>
    public Token? Trait => TraitType?.Name;

    /// <summary>
    /// Whether the result of an application can be the left operand of the next one, so that a chain of this operator
    /// groups left to right. It can when the declared result is named like the left operand, as `Bool` is in `&amp;&amp;`,
    /// or like a type argument of the trait, which each impl chooses, as `R` of `Add&lt;A, B, R&gt;`. A comparison
    /// yields `Bool` from two `T`, so its result is never its left operand, and `a &lt; b &lt; c` is no chain. A result
    /// that is not a plain named type, such as a grouped or a union type, does not chain: refusing is loud, and a
    /// wrong grouping would be silent.
    /// </summary>
    public bool Chains
    {
        get
        {
            if (Returns is not NamedTypeRef returned || Parameters.Parameters.Count == 0)
            {
                return false;
            }

            var result = returned.Name.Text;
            if (Parameters.Parameters[0].Type is NamedTypeRef left && left.Name.Text == result)
            {
                return true;
            }

            if (TraitType?.Arguments is not { } arguments)
            {
                return false;
            }

            foreach (var argument in arguments.Arguments)
            {
                if (argument.Type is NamedTypeRef named && named.Name.Text == result)
                {
                    return true;
                }
            }

            return false;
        }
    }

    public override void Accept(IItemVisitor visitor) => visitor.VisitOperator(this);

    public override IEnumerable<object?> Parts() =>
        [Keyword, Fixity, .. GlyphTokens, Attributes, Parameters, Arrow, Returns, Body];
}
