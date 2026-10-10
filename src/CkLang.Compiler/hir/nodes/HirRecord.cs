namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`Name { field: value }`, a record literal naming every field; a variant is named by its path or bare.</summary>
public sealed class HirRecord : HirExpression
{
    /// <summary>The record's name, or a variant's path.</summary>
    public required IReadOnlyList<HirPathSegment> Name { get; init; }

    public required IReadOnlyList<HirFieldValue> Fields { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitRecord(this);
}
