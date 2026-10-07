using System.Diagnostics.CodeAnalysis;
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
    /// Whether <paramref name="condition"/> is known, so it picks between <paramref name="then"/> and
    /// <paramref name="otherwise"/>, with the branch it takes, null for none, in <paramref name="taken"/>. No filter
    /// keeps every element, so it always takes <paramref name="then"/>.
    /// </summary>
    public static bool Picks(this KnownValues known, [NotNullWhen(false)] Expression? condition, Block then, Block? otherwise,
        out Block? taken)
    {
        var value = condition is null ? 1 : condition.Accept(known);
        taken = value is null ? null : value != 0 ? then : otherwise;
        return value is not null;
    }
}
