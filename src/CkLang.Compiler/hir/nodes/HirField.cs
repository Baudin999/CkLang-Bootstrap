using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`target.name`, a read of one record field.</summary>
public sealed class HirField : HirExpression
{
    public required HirExpression Target { get; init; }

    public required Token Name { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitField(this);
}
