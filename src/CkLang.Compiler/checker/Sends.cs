using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds a send, `Supervisor::send&lt;A&gt;(m)` or the `Supervisor::ask&lt;A&gt;(m)` an await sends, to an actor
/// with a receive for the type of m: A has an `Inbox` for it, which a `receive&lt;M, N&gt;` of A declares. The guard
/// `where A is Actor` holds that A is an actor, and a guard names a trait of one type parameter alone so far, so it
/// cannot say that A has an Inbox for M; this does. It
/// holds the other half of a send too: the answer type of the receive picks the path of the send. A receive that
/// answers Unit is fire and forget, so a `send` goes to it and an await of it is refused; one that answers a
/// value is awaited, so an await goes to it and a plain `send` is refused.
/// </summary>
public sealed class Sends(TraitRoster roster, IReadOnlyList<HirTrait> traits, ErrorSink sink)
{
    private readonly HirTrait? _inbox = traits.FirstOrDefault(trait => trait.Head.Name.Is(ActorDesugaring.InboxTrait));
    private readonly HirTrait? _receive = traits.FirstOrDefault(trait => trait.Head.Name.Is(ActorDesugaring.ReceiveTrait));

    /// <summary>
    /// The type of the answer <paramref name="actor"/> gives a message of type <paramref name="message"/>, which a send
    /// already holds it has a receive for: the result of that receive, the last type of its `Receive&lt;A, M, F,
    /// R&gt;`.
    /// </summary>
    public CkType Answer(CkType actor, CkType message)
    {
        foreach (var key in roster.Keys(_receive!))
        {
            if (key[0].Equals(actor) && key[1].Equals(message))
            {
                return key[^1];
            }
        }

        throw new InvalidOperationException($"compiler bug: `{actor}` has a mailbox for `{message}` and no receive of it");
    }

    /// <summary>
    /// Refuses <paramref name="call"/>, which <paramref name="resolved"/> answers at <paramref name="types"/>, when it
    /// sends an actor a message it has no receive for, or when a `send` goes to a receive that answers a value,
    /// or an `ask`, which an await sends, to one that answers Unit.
    /// </summary>
    public void Require(HirCalling call, ResolvedCall resolved, IReadOnlyList<CkType> types)
    {
        if (!Sending(resolved))
        {
            return;
        }

        var (actor, message) = (types[0], types[1]);
        if (roster.Impl(_inbox!, [actor, message]) is not null)
        {
            RequirePath(call, resolved, actor, message);
            return;
        }

        throw Refuse.At(sink, call, $"`{actor}` has no receive for a message of type `{message}`",
            $"Declare `fn receive<{message}, N>(message: {message}) -> …` in the actor `{actor}`, or send it a message one of its receives takes.",
            ErrorCodes.NoReceiveForMessage);
    }

    /// <summary>
    /// Refuses <paramref name="call"/> when its path does not fit the answer of the receive it sends to: a plain send to
    /// a receive that answers a value, whose answer nothing takes, or an await of one that answers Unit, which writes no
    /// answer to wait for.
    /// </summary>
    private void RequirePath(HirCalling call, ResolvedCall resolved, CkType actor, CkType message)
    {
        var answer = Answer(actor, message);
        var answers = answer is not UnitType;
        if (IsSend(resolved) && answers)
        {
            throw Refuse.At(sink, call, $"`{Spans.Text(call)}` sends to the receive of `{actor}` for a `{message}` without awaiting its answer `{answer}`",
                $"A receive that answers a value is awaited: write `await Supervisor::send<{actor}>(…)` in a receive, or let the receive answer Unit.",
                ErrorCodes.SendToAnsweringReceive);
        }

        if (!IsSend(resolved) && !answers)
        {
            throw Refuse.At(sink, call, $"`{Spans.Text(call)}` awaits the answer of `{actor}` to a `{message}`, whose receive answers Unit",
                $"A receive that answers Unit is fire and forget: send with `Supervisor::send<{actor}>(…)` alone, or let the receive answer a value.",
                ErrorCodes.AwaitOfFireAndForget);
        }
    }

    /// <summary>
    /// Whether <paramref name="resolved"/> is the Supervisor's `send`, which the stdlib's Actors unit declares
    /// with its `Inbox`.
    /// </summary>
    public bool IsSend(ResolvedCall resolved) => Supervised(resolved) && resolved.Function.Name.Is(ActorDesugaring.SendOperation);

    /// <summary>
    /// Whether <paramref name="resolved"/> is the Supervisor's `send` or its `ask`, the two that post a message
    /// into a mailbox.
    /// </summary>
    private bool Sending(ResolvedCall resolved)
    {
        if (!Supervised(resolved))
        {
            return false;
        }

        return resolved.Function.Name.Is(ActorDesugaring.SendOperation) || resolved.Function.Name.Is(ActorDesugaring.AskOperation);
    }

    /// <summary>
    /// Whether <paramref name="resolved"/> is an operation of the Supervisor of the stdlib's Actors unit, which
    /// declares it with its `Inbox`: the effect of the operation it calls, whether its provider answers it or, in the
    /// stdlib, each program's build wires it.
    /// </summary>
    private bool Supervised(ResolvedCall resolved)
    {
        if (_inbox is null)
        {
            return false;
        }

        var effect = resolved.Through?.Effect ?? resolved.Wired;
        return effect == ActorDesugaring.SupervisorEffect;
    }
}
