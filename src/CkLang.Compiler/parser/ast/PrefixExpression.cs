using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`op operand` for a prefix operator, as in `!done`.</summary>
public sealed class PrefixExpression(SourceText file, Token op, Expression operand, Choice? written)
    : OperatorExpression(file, op, written)
{
    public Expression Operand { get; } = operand;

    public override bool Infix => false;

    public override IReadOnlyList<Expression> Operands => [Operand];

    public override IEnumerable<object?> Parts() => [Operator, Operand];
}
