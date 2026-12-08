namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `greet("world");`, a call written as a statement, whose result no one reads. The checker refuses it unless the call
/// answers Unit, or it is the write of the receiver a region `mut xs { xs.clear(2); }` limits to.
/// </summary>
/// <param name="span">The statement.</param>
/// <param name="call">The call.</param>
/// <param name="writes">
/// For a call `p.m(…);` on a bare name, the write `mut p with p.m(…);` the statement is when it stands in the region
/// `mut p { … }` and answers p's type: the receiver built again as its place, and <paramref name="call"/> as its value.
/// Null for any other call.
/// </param>
public sealed class HirCallStatement(HirSpan span, HirCall call, HirWrite? writes) : HirStatement(span)
{
    public HirCall Call { get; } = call;

    public HirWrite? Writes { get; } = writes;

    /// <summary>Whether it is that write: the call answers the type of the name its region limits its writes to. The checker writes it.</summary>
    public Slot<bool> Rewrites { get; } = new(HirPass.Check, empty: false);

    /// <summary>
    /// Leaves <see cref="Writes"/> unwritten in <paramref name="phase"/>: the statement is no write, so its place is never
    /// checked. The call, which both hold, is the checker's own, and stays as it is.
    /// </summary>
    internal void Unwrite(HirPhase phase)
    {
        if (Writes is not { } write)
        {
            return;
        }

        write.Target.Abandon(phase);
        ((IHirSlot)write.Root).Abandon(phase);
    }

    protected override IEnumerable<HirNode?> Parts() => [Writes ?? (HirNode)Call];

    protected override IEnumerable<IHirSlot> Slots() => [Rewrites];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitCallStatement(this);
}
