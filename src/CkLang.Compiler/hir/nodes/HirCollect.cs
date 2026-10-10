namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A comprehension in core terms: the list its <see cref="Loop"/> writes, one element per <see cref="HirYield"/> it runs. Like a list literal, it takes its type from where it is written.</summary>
public sealed class HirCollect(HirSpan span, HirLoop loop) : HirExpression(span)
{
    public HirLoop Loop { get; } = loop;

    protected override IEnumerable<HirNode?> Parts() => [Loop];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitCollect(this);
}
