using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds a call of the Supervisor's operations that names an actor by its type to an actor: `Supervisor::stop&lt;A&gt;()`
/// and `Supervisor::SendMessage&lt;A&gt;(m)` name a type with an impl of `Actor`, and a send names one with a
/// `Mailbox` for the type of m, which a `receive&lt;M, N&gt;` of A declares. The provider reaches both through those
/// impls, so a call refused here would find none there.
/// </summary>
public sealed class Sends(TraitRoster roster, IReadOnlyList<HirTrait> traits, ErrorSink sink)
{
    private readonly HirTrait? _actor = traits.FirstOrDefault(trait => trait.Head.Name.Is(ActorDesugaring.ActorTrait));
    private readonly HirTrait? _mailbox = traits.FirstOrDefault(trait => trait.Head.Name.Is(ActorDesugaring.MailboxTrait));

    /// <summary>
    /// Refuses <paramref name="call"/>, which <paramref name="resolved"/> answers at <paramref name="types"/>, when it is
    /// an operation of the Supervisor that names a type that is no actor, or sends a message the actor has no receive for.
    /// </summary>
    public void Require(HirCalling call, ResolvedCall resolved, IReadOnlyList<CkType> types)
    {
        if (resolved.Through is not { Effect: ActorDesugaring.SupervisorEffect } || types.Count == 0 || _actor is null || _mailbox is null)
        {
            return;
        }

        var actor = types[0];
        if (roster.Impl(_actor, [actor]) is null)
        {
            throw Refuse.At(sink, call, $"`{actor}` is no actor, so the Supervisor has none to {Verb(resolved)}",
                "Name an actor the project declares with `actor`.", ErrorCodes.NoActor);
        }

        if (resolved.Function.Name.Is(ActorDesugaring.SendOperation) && roster.Impl(_mailbox, [actor, types[1]]) is null)
        {
            throw Refuse.At(sink, call, $"`{actor}` has no receive for a message of type `{types[1]}`",
                $"Declare `fn receive<{types[1]}, N>(message: {types[1]}) -> …` in the actor `{actor}`, or send it a message one of its receives takes.",
                ErrorCodes.NoReceiveForMessage);
        }
    }

    private static string Verb(ResolvedCall resolved) => resolved.Function.Name.Is(ActorDesugaring.SendOperation) ? "send to" : "stop";
}
