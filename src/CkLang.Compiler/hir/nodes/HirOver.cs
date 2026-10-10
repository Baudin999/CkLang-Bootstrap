namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`for n in l` or `for (n, i) in l`: once per element of a sized list, or once per number below a known N.</summary>
public sealed class HirOver(HirSpan span, HirLoopVariable value, HirLoopVariable? index, HirExpression iterable) : HirLoopHead(span)
{
    public HirLoopVariable Value { get; } = value;

    /// <summary>The element's index, or null.</summary>
    public HirLoopVariable? Index { get; } = index;

    public HirExpression Iterable { get; } = iterable;

    protected override IEnumerable<HirNode?> Parts() => [Value, Index, Iterable];

    public override T Accept<T>(IHirLoopHeadVisitor<T> visitor) => visitor.VisitOver(this);
}
