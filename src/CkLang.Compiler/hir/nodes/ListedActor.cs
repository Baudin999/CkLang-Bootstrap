namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// An actor the config lists, by its name, and its crash policy: whether the Supervisor restarts it, with its fields
/// back at their declared values, when a send finds its ring full, or stops it.
/// </summary>
public sealed record ListedActor(string Name, bool RestartsOnCrash);
