using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds a send, `Supervisor::SendMessage&lt;A&gt;(m)`, to an actor with a receive for the type of m: A has a `Mailbox`
/// for it, which a `receive&lt;M, N&gt;` of A declares. The guard `where A is Actor` holds that A is an actor, and a
/// guard names a trait of one type parameter alone so far, so it cannot say that A has a Mailbox for M; this does.
/// </summary>
public sealed class Sends(TraitRoster roster, IReadOnlyList<HirTrait> traits, ErrorSink sink)
{
    private readonly HirTrait? _mailbox = traits.FirstOrDefault(trait => trait.Head.Name.Is(ActorDesugaring.MailboxTrait));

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

    /// <summary>Whether <paramref name="resolved"/> is the Supervisor's `SendMessage`, which the stdlib's Actors unit declares with its `Mailbox`.</summary>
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

        return resolved.Function.Name.Is(ActorDesugaring.SendOperation);
    }
}
