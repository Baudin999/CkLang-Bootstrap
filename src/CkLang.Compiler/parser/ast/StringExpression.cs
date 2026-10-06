using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A string literal, quotes included in its token.</summary>
public sealed class StringExpression(SourceText file, Token literal) : Expression(file)
{
    public Token Literal { get; } = literal;

    public override IEnumerable<object?> Parts() => [Literal];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitString(this);
}
