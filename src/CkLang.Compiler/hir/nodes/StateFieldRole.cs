namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// What a field of state holds: a value its source writes, as a mock's fields and an actor's own are, the mark the
/// Supervisor sets once an actor stops, or the ring of one receive of an actor, which a send copies its message into.
/// </summary>
public enum StateFieldRole
{
    Written,
    Stopped,
    Ring,
}
