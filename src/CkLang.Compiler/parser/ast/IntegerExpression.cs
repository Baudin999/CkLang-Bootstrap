using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A decimal integer literal, negative after a `-`: `-128` is the one value minus 128, never the negation of 128.
/// </summary>
public sealed class IntegerExpression(SourceText file, Token? sign, Token literal) : Expression(file)
{
    public Token? Sign { get; } = sign;

    public Token Literal { get; } = literal;

    public override IEnumerable<object?> Parts() => [Sign, Literal];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitInteger(this);
}
