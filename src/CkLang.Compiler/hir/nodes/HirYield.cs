namespace CkLang.Compiler.Hir.Nodes;

/// <summary>Writes one element of the list a <see cref="HirCollect"/> builds. The builder puts each yield in the body of its collect's loop, directly or in the filter's `if`, so it belongs to the innermost collect around it, and no other loop stands between them. Its span is synthetic: it points at the element's value, or where the value is missing.</summary>
public sealed class HirYield(HirSpan span, HirExpression? value) : HirStatement(span)
{
    /// <summary>The element, or null when the comprehension's body ends without one.</summary>
    public HirExpression? Value { get; } = value;

    protected override IEnumerable<HirNode?> Parts() => [Value];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitYield(this);
}
