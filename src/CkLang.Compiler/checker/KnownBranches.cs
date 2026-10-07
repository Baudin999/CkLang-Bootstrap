using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The one dead-branch rule. A known condition picks its branch at compile time, and the other branch is dead: the
/// checker counts no call site in it, flow counts no read, and lowering emits nothing for it. An `if` and a
/// comprehension's filter both choose by it.
/// </summary>
public static class KnownBranches
{
    /// <summary>
    /// Whether the condition of <paramref name="choice"/> is known, with the branch it takes, null for none, in
    /// <paramref name="taken"/>.
    /// </summary>
    public static bool Picks(this KnownValues known, Choice choice, out Block? taken)
    {
        var value = choice.Condition.Accept(known);
        taken = value is null ? null : value != 0 ? choice.Then : choice.Otherwise;
        return value is not null;
    }
}
