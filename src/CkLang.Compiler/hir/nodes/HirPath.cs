using CkLang.Compiler.Hir.Checked;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`a::b`, a path, as `Floor::iadd&lt;i8&gt;`; a lone name is one only when it carries type arguments.</summary>
public sealed class HirPath(HirSpan span, IReadOnlyList<HirPathSegment> segments) : HirExpression(span)
{
    public IReadOnlyList<HirPathSegment> Segments { get; } = segments;

    /// <summary>The variant it builds, or null. The checker writes it.</summary>
    public Slot<CheckedRecord?> Builds { get; } = new(HirPass.Check, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [.. Segments];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Builds];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitPath(this);
}
