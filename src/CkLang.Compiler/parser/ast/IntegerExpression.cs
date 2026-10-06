using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A decimal integer literal.</summary>
public sealed class IntegerExpression(SourceText file, Token literal) : Expression(file)
{
    public Token Literal { get; } = literal;

    public override IEnumerable<object?> Parts() => [Literal];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitInteger(this);
}
