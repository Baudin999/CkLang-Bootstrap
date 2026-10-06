using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`target[index]`, one element of a list.</summary>
public sealed class IndexExpression(SourceText file, Expression target, Token open, Expression index, Token close)
    : Expression(file)
{
    public Expression Target { get; } = target;

    public Token Open { get; } = open;

    public Expression Index { get; } = index;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Target, Open, Index, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitIndex(this);
}
