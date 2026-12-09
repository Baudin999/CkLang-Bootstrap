namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// An actor the config lists, by its name; its crash policy, whether the Supervisor restarts it, with its fields back
/// at their declared values, when a send finds a mailbox of it full, or stops it; and the impl of `Mailbox` its calls
/// live in, by the name of its type, as `OrderedMailbox`.
/// </summary>
public sealed record ListedActor(string Name, bool RestartsOnCrash, string Mailbox)
{
    /// <summary>
    /// The mailbox of an actor the config writes none for: its calls start in the order they were sent.
    /// </summary>
    public const string DefaultMailbox = "OrderedMailbox";

    /// <summary>
    /// The policy and the mailbox of an actor the config does not list, which is refused: the defaults.
    /// </summary>
    public static ListedActor Unlisted(string name) => new(name, RestartsOnCrash: true, DefaultMailbox);
}
