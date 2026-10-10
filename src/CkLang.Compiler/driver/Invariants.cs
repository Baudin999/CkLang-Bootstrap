using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Driver;

/// <summary>
/// What every parsed project holds, the stdlib's units included: every node of its HIR lies in the node that holds it,
/// as <see cref="SpanRule"/> says, every slot of a node is one it lists, as <see cref="SlotRule"/> says, every name
/// points at the one symbol its declaration holds, as <see cref="IdentityRule"/> says, every local and lambda is owned
/// by the very symbol its enclosing declaration holds, as <see cref="OwnerRule"/> says, and the resolver and the checker
/// agree on every name, as <see cref="Agreement"/> says. Every compiler test and `ckc invariants` hold a project to this
/// one set.
/// </summary>
public static class Invariants
{
    /// <summary>Each invariant the project breaks, in the order above, with every violation of it; none means it holds them all.</summary>
    public static IReadOnlyList<(string Invariant, IReadOnlyList<string> Violations)> Broken(Project project, Stdlib stdlib) =>
    [
        .. Of("the HIR breaks its span rule", SpanRule.Violations(project.Hir)),
        .. Of("the HIR breaks its slot rule", SlotRule.Violations(project.Hir)),
        .. Of("the HIR breaks its identity rule", IdentityRule.Violations(project.Hir)),
        .. Of("the HIR breaks its owner rule", OwnerRule.Violations(project.Hir)),
        .. Of("the resolver and the checker disagree", Agreement.Of(project, stdlib)),
    ];

    private static IEnumerable<(string, IReadOnlyList<string>)> Of(string invariant, IEnumerable<string> violations)
    {
        IReadOnlyList<string> all = [.. violations];
        return all.Count == 0 ? [] : [(invariant, all)];
    }
}
