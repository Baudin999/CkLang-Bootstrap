namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `await Supervisor::send&lt;Store&gt;(m)` in core terms. <see cref="Asked"/> binds what the operand, the send as it is
/// written, answers once the checker holds it to the Supervisor's `send` and sends it as an `ask`:
/// `let await.askedK: Option&lt;MailTicket&gt; = Supervisor::ask&lt;Store&gt;(m)`. `None` says the Supervisor did not
/// deliver the message, and the call never goes on. `Some` holds the ticket of the slot whose answer the call waits on,
/// which <see cref="Ticket"/>, `await.ticketK: MailTicket`, binds. The call then stops at its await point
/// <see cref="Point"/>, counted from 1 in the order its function's awaits are written, its frame waiting in its own slot
/// beside the ticket, until the Supervisor sees that slot filled and goes on with the call. Then it is the answer
/// <see cref="Answer"/>, `Supervisor::takeAnswer(await.ticketK)`, holds: `Some` answer, or `None` when the call it
/// awaited was flushed, which flushes this one too: it never goes on. The checker pins the actor and the message of the
/// answer after the send's, and the answer's type after the receive the message reaches. Its span is the written
/// `await …`, and every node it holds lies in it.
/// </summary>
public sealed class HirAwait(HirSpan span, HirLet asked, HirBindingPattern ticket, HirCall answer, int point) : HirExpression(span)
{
    public HirLet Asked { get; } = asked;

    public HirBindingPattern Ticket { get; } = ticket;

    public HirCall Answer { get; } = answer;

    public int Point { get; } = point;

    protected override HirNode?[] Parts() => [Asked, Ticket, Answer];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitAwait(this);
}
