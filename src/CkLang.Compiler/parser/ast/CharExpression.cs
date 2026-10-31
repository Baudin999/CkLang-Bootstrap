using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A char literal, quotes included in its token: `'a'`, `'\n'`.</summary>
public sealed class CharExpression(SourceText file, Token literal) : Expression(file)
{
    public Token Literal { get; } = literal;

    public override IEnumerable<object?> Parts() => [Literal];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitChar(this);
}
