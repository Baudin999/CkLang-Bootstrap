namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`while&lt;N&gt; condition`: while the condition holds, at most N times.</summary>
public sealed class HirWhile(HirSpan span, HirExpression bound, HirExpression condition) : HirLoopHead(span)
{
    /// <summary>The bound N as written: an integer literal, or a read of a constant, `steps` or `Life::steps`.</summary>
    public HirExpression Bound { get; } = bound;

    public HirExpression Condition { get; } = condition;

    /// <summary>The most iterations it takes, read once from its bound. The checker writes it.</summary>
    public Slot<Int128?> Most { get; } = Slot<Int128?>.Abandonable(HirPass.Check, null);

    protected override IEnumerable<HirNode?> Parts() => [Bound, Condition];

    protected override IEnumerable<IHirSlot> Slots() => [Most];

    public override T Accept<T>(IHirLoopHeadVisitor<T> visitor) => visitor.VisitWhile(this);
}
