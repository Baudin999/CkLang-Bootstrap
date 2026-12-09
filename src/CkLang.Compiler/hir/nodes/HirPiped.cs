namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// The value coming down a pipe into a step by its name, the one argument of the call the builder writes for it: the
/// sides of that value the step's parameter names. Its span is the chain up to the step, the text of that value.
/// </summary>
public sealed class HirPiped(HirSpan span) : HirExpression(span)
{
    /// <summary>
    /// The chain's first value, when the step is the first: the place a mut parameter of the step is lent, as the direct
    /// call lends it, written where it lies, whole or the one side of it the step takes. Null for any other step, whose
    /// value is a call's answer, which no place holds. The checker writes it.
    /// </summary>
    public Slot<HirExpression?> Source { get; } = new(HirPass.Check, empty: null);

    /// <summary>
    /// Whether the step takes several sides of <see cref="Source"/>'s union of more: those sides do not lie in it as a
    /// value of the smaller union, which the step gets retagged into a value of its own, so no place holds what a mut
    /// parameter of the step would write. The checker writes it.
    /// </summary>
    public Slot<bool> Apart { get; } = new(HirPass.Check, empty: false);

    protected override IEnumerable<HirNode?> Parts() => [];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Source, Apart];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitPiped(this);
}
