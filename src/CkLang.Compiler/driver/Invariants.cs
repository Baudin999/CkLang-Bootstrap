using System.Runtime.ExceptionServices;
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
    /// <summary>
    /// What holding one invariant found: every violation of it, and what it threw, if it threw. A throw ends that
    /// invariant alone, so it keeps the violations it found before and hides no other invariant's.
    /// </summary>
    public sealed record Held(string Invariant, IReadOnlyList<string> Violations, ExceptionDispatchInfo? Thrown);

    private static readonly (string Invariant, Func<Project, Stdlib, IEnumerable<string>> Violations)[] Rules =
    [
        ("the HIR breaks its span rule", (project, _) => SpanRule.Violations(project.Hir)),
        ("the HIR breaks its slot rule", (project, _) => SlotRule.Violations(project.Hir)),
        ("the HIR breaks its identity rule", (project, _) => IdentityRule.Violations(project.Hir)),
        ("the HIR breaks its owner rule", (project, _) => OwnerRule.Violations(project.Hir)),
        ("the resolver and the checker disagree", Agreement.Of),
    ];

    /// <summary>
    /// Each invariant in the order above, each held on its own: its violations, none when it holds, and what it threw.
    /// Whether a throw is a reported failure or a defect is the caller's to say.
    /// </summary>
    public static IReadOnlyList<Held> Hold(Project project, Stdlib stdlib) =>
        [.. Rules.Select(rule => Of(rule.Invariant, () => rule.Violations(project, stdlib)))];

    /// <summary>
    /// Rethrows what holding the invariants threw: nothing when no invariant threw, the one throw as it was thrown, and
    /// every throw at once in one <see cref="AggregateException"/> that holds each in full when more than one did.
    /// </summary>
    public static void Rethrow(IReadOnlyList<Held> held)
    {
        var thrown = held.Select(rule => rule.Thrown).OfType<ExceptionDispatchInfo>().ToList();
        if (thrown is [var one])
        {
            one.Throw();
        }

        if (thrown.Count > 1)
        {
            throw new AggregateException(thrown.Select(rule => rule.SourceException));
        }
    }

    private static Held Of(string invariant, Func<IEnumerable<string>> violations)
    {
        var found = new List<string>();
        try
        {
            foreach (var violation in violations())
            {
                found.Add(violation);
            }

            return new(invariant, found, null);
        }
        catch (Exception thrown)
        {
            return new(invariant, found, ExceptionDispatchInfo.Capture(thrown));
        }
    }
}
