namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`[a, b]`, a list literal, which takes its capacity from where it is written.</summary>
public sealed class HirList(HirSpan span, IReadOnlyList<HirExpression> elements) : HirExpression(span)
{
    public IReadOnlyList<HirExpression> Elements { get; } = elements;

    protected override IEnumerable<HirNode?> Parts() => [.. Elements];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitList(this);
}
