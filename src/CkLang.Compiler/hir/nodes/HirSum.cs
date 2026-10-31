namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `a + b` inside `&lt;…&gt;`, as of `Decimal&lt;a + b&gt;`: a number a type takes, the sum of its terms, each in the
/// order it is written. The checker holds each term to a value parameter.
/// </summary>
public sealed class HirSum(HirSpan span, IReadOnlyList<HirType> terms) : HirTypeArgument(span)
{
    public IReadOnlyList<HirType> Terms { get; } = terms;

    /// <summary>Each sum <paramref name="node"/> holds, in the order it is written.</summary>
    public static IEnumerable<HirSum> In(HirNode node) => node is HirSum sum ? [sum] : node.Children.SelectMany(In);

    protected override IEnumerable<HirNode?> Parts() => [.. Terms];

    public override T Accept<T>(IHirTypeArgumentVisitor<T> visitor) => visitor.VisitSum(this);
}
