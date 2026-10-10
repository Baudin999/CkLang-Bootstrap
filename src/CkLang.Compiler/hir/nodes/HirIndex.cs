namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`target[index]`, one element of a list.</summary>
public sealed class HirIndex : HirExpression
{
    public required HirExpression Target { get; init; }

    public required HirExpression Index { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitIndex(this);
}
