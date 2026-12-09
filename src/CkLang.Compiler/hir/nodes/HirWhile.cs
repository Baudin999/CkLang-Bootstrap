using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`while&lt;N&gt; condition`: while the condition holds, at most N times.</summary>
public sealed class HirWhile(HirSpan span, HirExpression bound, HirExpression condition) : HirLoopHead(span)
{
    /// <summary>
    /// The bound N as written: an integer literal, a read of a constant, `steps` or `Life::steps`, or an integer value
    /// parameter, `n`.
    /// </summary>
    public HirExpression Bound { get; } = bound;

    public HirExpression Condition { get; } = condition;

    /// <summary>
    /// The most iterations it takes, read once from its bound: a number, or the integer value parameter each instance
    /// pins. The checker writes it.
    /// </summary>
    public Slot<CkType?> Most { get; } = Slot<CkType?>.Abandonable(HirPass.Check, null);

    protected override IEnumerable<HirNode?> Parts() => [Bound, Condition];

    protected override IEnumerable<IHirSlot> Slots() => [Most];

    public override T Accept<T>(IHirLoopHeadVisitor<T> visitor) => visitor.VisitWhile(this);
}
