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
    public Token? Trait => TraitOf(Attributes);

    /// <summary>The method of the body `trait.method(…)`, or null when the body is written out.</summary>
    public Token? Method =>
        Body.Tail is CallExpression { Callee: FieldExpression { Target: NameExpression witness } method } && witness.Name.Is(Syntax.Trait)
            ? method.Name
            : null;

    /// <summary>
    /// The `if` a body without a trait is written out as, as `if a { b } else { false }`, when its condition and its two
    /// branches each are a parameter or `true` or `false` and it reads each parameter once; else null.
    /// </summary>
    public Choice? Choice { get; } = WrittenIf(attributes, parameters, body);

    /// <summary>
    /// The `if` an application over <paramref name="operands"/> stands for: <see cref="Choice"/> with each operand read
    /// where the body reads its parameter, so an operand runs only when the branch that reads it runs. Null when the body
    /// is not such an `if`.
    /// </summary>
    public Choice? Apply(IReadOnlyList<Expression> operands)
    {
        if (Choice is not { } body)
        {
            return null;
        }

        var names = Names(Parameters);
        return new Choice(Read(body.Condition, names, operands), Block.Braceless(Read(body.Then.Tail!, names, operands)),
            Block.Braceless(Read(body.Otherwise!.Tail!, names, operands)));
    }

    /// <summary><paramref name="part"/> of the written body, with the operand in place of a parameter it reads.</summary>
    private static Expression Read(Expression part, List<string> names, IReadOnlyList<Expression> operands) =>
        part is NameExpression name ? operands[names.IndexOf(name.Name.Text)] : part;

    public override void Accept(IItemVisitor visitor) => visitor.VisitOperator(this);

    public override IEnumerable<object?> Parts() =>
        [Keyword, Fixity, .. GlyphTokens, Attributes, Parameters, Arrow, Returns, Body];

    private static Choice? WrittenIf(AttributeBlock attributes, ParameterList parameters, FnBody body)
    {
        if (TraitOf(attributes) is not null
            || body is not { Statements.Count: 0, Tail: IfExpression { Choice: var choice } }
            || choice is not { Then: { Statements.Count: 0, Tail: { } then }, Otherwise: { Statements.Count: 0, Tail: { } otherwise } })
        {
            return null;
        }

        Expression[] parts = [choice.Condition, then, otherwise];
        var read = parts.OfType<NameExpression>().Select(name => name.Name.Text);
        return parts.All(part => part is BoolExpression or NameExpression) && read.Order().SequenceEqual(Names(parameters).Order())
            ? choice
            : null;
    }

    private static Token? TraitOf(AttributeBlock attributes) => attributes.Find(Syntax.Trait)?.Type?.Name;

    private static List<string> Names(ParameterList parameters) => [.. parameters.Parameters.Select(parameter => parameter.Name.Text)];
}
