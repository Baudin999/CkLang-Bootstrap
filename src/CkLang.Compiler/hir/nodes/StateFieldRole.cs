namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// What a field of state holds: a value its source writes, as a mock's fields and an actor's own are and as the
/// desugaring writes an actor's crash mark and mailboxes, or the mark the Supervisor sets once an actor stops.
/// </summary>
public enum StateFieldRole
{
    Written,
    Stopped,
}
