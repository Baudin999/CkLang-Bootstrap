using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`(inner)`, grouping only.</summary>
public sealed class ParenExpression(SourceText file, Token open, Expression inner, Token close) : Expression(file)
{
    public Token Open { get; } = open;

    public Expression Inner { get; } = inner;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Open, Inner, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitParen(this);
}
