using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A fractional literal, negative after a `-`: `-2.5` is the one value minus two and a half.</summary>
public sealed class FractionExpression(SourceText file, Token? sign, Token literal) : Expression(file)
{
    public Token? Sign { get; } = sign;

    public Token Literal { get; } = literal;

    public override IEnumerable<object?> Parts() => [Sign, Literal];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitFraction(this);
}
