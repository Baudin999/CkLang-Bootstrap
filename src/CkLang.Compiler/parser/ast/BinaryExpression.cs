using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`left op right` for an infix operator.</summary>
public sealed class BinaryExpression(SourceText file, Expression left, Token op, Expression right, Choice? written)
    : OperatorExpression(file, op, written)
{
    public Expression Left { get; } = left;

    public Expression Right { get; } = right;

    public override bool Infix => true;

    public override IReadOnlyList<Expression> Operands => [Left, Right];

    public override IEnumerable<object?> Parts() => [Left, Operator, Right];
}
