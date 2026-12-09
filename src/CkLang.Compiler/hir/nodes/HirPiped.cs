namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// The value coming down a pipe into a step by its name, the one argument of the call the builder writes for it: the
/// sides of that value the step's parameter names. Its span is the chain up to the step, the text of that value.
/// </summary>
public sealed class HirPiped(HirSpan span) : HirExpression(span)
{
    /// <summary>
    /// The chain's first value, when the step is the first and takes that value whole or one side of it, which lies in
    /// its payload: the place a mut parameter of the step is lent, as the direct call lends it, written where it lies.
    /// Null for any other step, whose value no place holds, and for several sides of more, retagged into a value of
    /// their own. The checker writes it.
    /// </summary>
    public Slot<HirExpression?> Source { get; } = new(HirPass.Check, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Source];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitPiped(this);
}
