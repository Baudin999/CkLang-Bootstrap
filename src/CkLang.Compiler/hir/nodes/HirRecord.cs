using CkLang.Compiler.Hir.Checked;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`Name { field: value }`, a record literal naming every field; a variant is named by its path or bare.</summary>
public sealed class HirRecord(HirSpan span, IReadOnlyList<HirPathSegment> name, IReadOnlyList<HirFieldValue> fields) : HirExpression(span)
{
    /// <summary>The record's name, or a variant's path.</summary>
    public IReadOnlyList<HirPathSegment> Name { get; } = name;

    public IReadOnlyList<HirFieldValue> Fields { get; } = fields;

    /// <summary>The variant it builds, or null. The checker writes it.</summary>
    public Slot<CheckedRecord?> Builds { get; } = new(HirPass.Check, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [.. Name, .. Fields];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Builds];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitRecord(this);
}
