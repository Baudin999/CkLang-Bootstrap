namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`Int or NoPath`: a union of types, each side in the order it is written. A side may be a union itself.</summary>
public sealed class HirUnionType(HirSpan span, IReadOnlyList<HirType> sides) : HirType(span)
{
    public IReadOnlyList<HirType> Sides { get; } = sides;

    protected override IEnumerable<HirNode?> Parts() => [.. Sides];

    public override T Accept<T>(IHirTypeVisitor<T> visitor) => visitor.VisitUnion(this);
}
