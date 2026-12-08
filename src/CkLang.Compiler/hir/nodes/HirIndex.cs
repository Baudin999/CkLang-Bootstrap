namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `target[index]`, one slot of a list: a read, which answers the slot's Option, or a place a write names, as in
/// `mut xs[i] with v` or `mut rows[1][0] with v`, which is the slot itself.
/// </summary>
public sealed class HirIndex(HirSpan span, HirExpression target, HirExpression index) : HirExpression(span)
{
    public HirExpression Target { get; } = target;

    public HirExpression Index { get; } = index;

    /// <summary>
    /// Whether it reads its slot, and answers `Some` with the element when the slot is filled and `None` when it is
    /// empty; false for a slot a write names. The checker writes it.
    /// </summary>
    public Slot<bool> Reads { get; } = new(HirPass.Check, empty: false);

    /// <summary>
    /// Whether it names the place its own write writes, read in the value of that write, as `rows[0]` in
    /// `mut rows[0] with rows[0].clear()`: the slot's value, which raises when the slot is empty. The checker writes it.
    /// </summary>
    public Slot<bool> Held { get; } = new(HirPass.Check, empty: false);

    protected override IEnumerable<HirNode?> Parts() => [Target, Index];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Reads, Held];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitIndex(this);
}
