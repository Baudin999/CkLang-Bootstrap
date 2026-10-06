using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`left op right` for an infix operator.</summary>
public sealed class BinaryExpression(SourceText file, Expression left, Token op, Expression right) : Expression(file)
{
    public Expression Left { get; } = left;

    public Token Operator { get; } = op;

    public Expression Right { get; } = right;

    public override IEnumerable<object?> Parts() => [Left, Operator, Right];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitBinary(this);
}
