namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`target[index]`, one element of a list.</summary>
public sealed class HirIndex(HirSpan span, HirExpression target, HirExpression index) : HirExpression(span)
{
    public HirExpression Target { get; } = target;

    public HirExpression Index { get; } = index;

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitIndex(this);
}
