namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`Name { field: value }`, a record literal naming every field; a variant is named by its path or bare.</summary>
public sealed class HirRecord(HirSpan span, IReadOnlyList<HirPathSegment> name, IReadOnlyList<HirFieldValue> fields) : HirExpression(span)
{
    /// <summary>The record's name, or a variant's path.</summary>
    public IReadOnlyList<HirPathSegment> Name { get; } = name;

    public IReadOnlyList<HirFieldValue> Fields { get; } = fields;

    protected override IEnumerable<HirNode?> Parts() => [.. Name, .. Fields];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitRecord(this);
}
