using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds a send, `Supervisor::SendMessage&lt;A&gt;(m)` or the `Supervisor::Ask&lt;A&gt;(m)` an await sends, to an actor with a receive for the type of m: A has a `Mailbox`
/// for it, which a `receive&lt;M, N&gt;` of A declares. The guard `where A is Actor` holds that A is an actor, and a
/// guard names a trait of one type parameter alone so far, so it cannot say that A has a Mailbox for M; this does.
/// </summary>
public sealed class Sends(TraitRoster roster, IReadOnlyList<HirTrait> traits, ErrorSink sink)
{
    private readonly HirTrait? _mailbox = traits.FirstOrDefault(trait => trait.Head.Name.Is(ActorDesugaring.MailboxTrait));
    private readonly HirTrait? _answers = traits.FirstOrDefault(trait => trait.Head.Name.Is(ActorDesugaring.AnsweredTrait));

    /// <summary>
    /// The type of the answer <paramref name="actor"/> gives a message of type <paramref name="message"/>, which a send
    /// already holds it has a receive for: the result of that receive, the third type of its `Answered`.
    /// </summary>
    public CkType Answer(CkType actor, CkType message)
    {
        foreach (var key in roster.Keys(_answers!))
        {
            if (key[0].Equals(actor) && key[1].Equals(message))
            {
                return key[2];
            }
        }

        throw new InvalidOperationException($"compiler bug: `{actor}` has a mailbox for `{message}` and no answers for it");
    }

    /// <summary>
    /// Refuses <paramref name="call"/>, which <paramref name="resolved"/> answers at <paramref name="types"/>, when it
    /// sends an actor a message it has no receive for.
    /// </summary>
    public void Require(HirCalling call, ResolvedCall resolved, IReadOnlyList<CkType> types)
    {
        if (!Sending(resolved))
        {
            return;
        }

        var (actor, message) = (types[0], types[1]);
        if (roster.Impl(_mailbox!, [actor, message]) is not null)
        {
            return;
        }

        throw Refuse.At(sink, call, $"`{actor}` has no receive for a message of type `{message}`",
            $"Declare `fn receive<{message}, N>(message: {message}) -> …` in the actor `{actor}`, or send it a message one of its receives takes.",
            ErrorCodes.NoReceiveForMessage);
    }

    /// <summary>
    /// Whether <paramref name="resolved"/> is the Supervisor's `SendMessage` or its `Ask`, which the stdlib's Actors unit
    /// declares with its `Mailbox`.
    /// </summary>
    private bool Sending(ResolvedCall resolved)
    {
        if (_mailbox is null)
        {
            return false;
        }

        if (resolved.Through is not { Effect: ActorDesugaring.SupervisorEffect })
        {
            return false;
        }

        return resolved.Function.Name.Is(ActorDesugaring.SendOperation) || resolved.Function.Name.Is(ActorDesugaring.AskOperation);
    }
}
