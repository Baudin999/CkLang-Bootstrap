namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `await Supervisor::SendMessage&lt;Store&gt;(m)` in core terms: the call sends the message so a call awaits its
/// answer, keeping the slot it lies in, <see cref="Ticket"/>, `let await.slot: Int = Supervisor::Ask&lt;Store&gt;(m)`;
/// then, while <see cref="Waits"/>, `Supervisor::Waits(await.slot)`, holds, it stops, its frame waiting in its own slot,
/// and asks again once the Supervisor runs it on; then it is the answer <see cref="Answer"/>,
/// `Supervisor::TakeAnswer(await.slot)`, holds in its one slot, or, when that slot is empty, the call it awaited was
/// flushed and it is flushed too: it never goes on. The checker pins the actor and the message of both after the ticket, and the answer's type
/// after the receive the message reaches. Its span is the written `await …`, and every node it holds lies in it.
/// </summary>
public sealed class HirAwait(HirSpan span, HirLet ticket, HirCall waits, HirCall answer) : HirExpression(span)
{
    public HirLet Ticket { get; } = ticket;

    public HirCall Waits { get; } = waits;

    public HirCall Answer { get; } = answer;

    protected override IEnumerable<HirNode?> Parts() => [Ticket, Waits, Answer];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitAwait(this);
}
