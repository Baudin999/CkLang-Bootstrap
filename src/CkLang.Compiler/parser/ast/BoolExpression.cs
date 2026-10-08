using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `true` or `false`, a value of Bool. Its synthetic form is the condition of a comprehension written without a
/// filter: `[for n in l => e]` means `[for n in l if true => e]`. No source spells that one, so it has no word, prints
/// nothing, and no node lists it among its parts.
/// </summary>
public sealed class BoolExpression(SourceText file, Token? word, bool value) : Expression(file)
{
    /// <summary>The word `true` or `false`, or null for the synthetic true.</summary>
    public Token? Word { get; } = word;

    public bool Value { get; } = value;

    /// <summary><paramref name="expression"/> when it is `true` or `false`, else null.</summary>
    public static BoolExpression? Literal(Expression? expression) => expression as BoolExpression;

    public override IEnumerable<object?> Parts() => [Word];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitBool(this);
}
