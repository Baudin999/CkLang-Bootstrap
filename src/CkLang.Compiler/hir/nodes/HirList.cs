namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`[a, b]`, a list literal, which takes its capacity from where it is written.</summary>
public sealed class HirList : HirExpression
{
    public required IReadOnlyList<HirExpression> Elements { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitList(this);
}
