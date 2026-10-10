using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`true` or `false`, written in a program or in Operators.ck.</summary>
public sealed class HirBool : HirExpression
{
    public required Token Word { get; init; }

    public required bool Value { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitBool(this);
}
