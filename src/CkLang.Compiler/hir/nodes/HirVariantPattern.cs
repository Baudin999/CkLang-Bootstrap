namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A variant or a record named other than bare, with the patterns of its values or fields: `Some(v)`,
/// `Some(Circle { r })`, `Some { a, b: p }`, `Shape::Circle { r }`, `Point { x }` or `Option&lt;Int&gt;::None`.
/// </summary>
public sealed class HirVariantPattern(HirSpan span, IReadOnlyList<HirPathSegment> path, HirPatternList? values) : HirPattern(span)
{
    /// <summary>The variant's name or path.</summary>
    public IReadOnlyList<HirPathSegment> Path { get; } = path;

    /// <summary>`(p)` or `{ a, b: p }`, the patterns of its value or its fields, or null.</summary>
    public HirPatternList? Values { get; } = values;

    protected override IEnumerable<HirNode?> Parts() => [.. Path, Values];

    public override T Accept<T>(IHirPatternVisitor<T> visitor) => visitor.VisitVariant(this);
}
