namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `await Supervisor::SendMessage&lt;Store&gt;(m)` in core terms. <see cref="Ticket"/> binds what the operand, the send as
/// it is written, answers once the checker holds it to the Supervisor's `SendMessage` and sends it as an `Ask`: the
/// ticket of the slot whose answer the call waits on, `let await.ticketK: MailTicket = Supervisor::Ask&lt;Store&gt;(m)`.
/// The call then stops at its await point <see cref="Point"/>, counted from 1 in the order its function's awaits are
/// written, its frame waiting in its own slot beside the ticket, until the Supervisor sees that slot filled and goes on
/// with the call. Then it is the answer <see cref="Answer"/>, `Supervisor::TakeAnswer(await.ticketK)`, holds: `Some`
/// answer, or `None` when the call it awaited was flushed, which flushes this one too: it never goes on. The checker
/// pins the actor and the message of the answer after the send's, and the answer's type after the receive the message
/// reaches. Its span is the written `await …`, and every node it holds lies in it.
/// </summary>
public sealed class HirAwait(HirSpan span, HirLet ticket, HirCall answer, int point) : HirExpression(span)
{
    public HirLet Ticket { get; } = ticket;

    public HirCall Answer { get; } = answer;

    public int Point { get; } = point;

    protected override IEnumerable<HirNode?> Parts() => [Ticket, Answer];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitAwait(this);
}
