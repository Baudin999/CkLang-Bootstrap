namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A variant named other than bare, with the values or fields it binds: `Some(v)`, `Some { a, b }`, `Shape::Circle { r }` or `Option&lt;Int&gt;::None`.</summary>
public sealed class HirVariantPattern(HirSpan span, IReadOnlyList<HirPathSegment> path, HirParameterList<HirPatternValue>? values) : HirPattern(span)
{
    /// <summary>The variant's name or path.</summary>
    public IReadOnlyList<HirPathSegment> Path { get; } = path;

    /// <summary>`(v)` or `{ a, b }`, the values or fields it binds, or null.</summary>
    public HirParameterList<HirPatternValue>? Values { get; } = values;

    protected override IEnumerable<HirNode?> Parts() => [.. Path, Values];

    public override T Accept<T>(IHirPatternVisitor<T> visitor) => visitor.VisitVariant(this);
}
