using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Driver;

/// <summary>
/// What every parsed project holds, the stdlib's units included: every node of its HIR lies in the node that holds it,
/// as <see cref="SpanRule"/> says, every slot of a node is one it lists, as <see cref="SlotRule"/> says, every name
/// points at the one symbol its declaration holds, as <see cref="IdentityRule"/> says, every local and lambda is owned
/// by the very symbol its enclosing declaration holds, as <see cref="OwnerRule"/> says. Every compiler test and
/// `ckc invariants` hold a project to this one set.
/// </summary>
public static class Invariants
{
    /// <summary>
    /// What holding one invariant found: every violation of it, and what it threw, if it threw. A throw ends that
    /// invariant alone, so it keeps the violations it found before and hides no other invariant's.
    /// </summary>
    public sealed record Held(string Invariant, IReadOnlyList<string> Violations, Exception? Thrown);

    private static readonly (string Invariant, Func<Project, IEnumerable<string>> Violations)[] Rules =
    [
        ("the HIR breaks its span rule", project => SpanRule.Violations(project.Hir)),
        ("the HIR breaks its slot rule", project => SlotRule.Violations(project.Hir)),
        ("the HIR breaks its identity rule", project => IdentityRule.Violations(project.Hir, project.Sink)),
        ("the HIR breaks its owner rule", project => OwnerRule.Violations(project.Hir, project.Sink)),
    ];

    /// <summary>
    /// Each invariant in the order above, each held on its own: its violations, none when it holds, and what it threw,
    /// which <see cref="Report"/> reports.
    /// </summary>
    public static IReadOnlyList<Held> Hold(Project project) =>
        [.. Rules.Select(rule => Of(rule.Invariant, () => rule.Violations(project)))];

    /// <summary>
    /// Reports into the project's sink what holding the invariants threw, each a defect of the compiler with no place:
    /// an invariant holds the whole HIR, so no one node was being worked on.
    /// </summary>
    public static void Report(IReadOnlyList<Held> held, Project project)
    {
        foreach (var thrown in held.Select(rule => rule.Thrown).OfType<Exception>())
        {
            project.Sink.Report(thrown, null);
        }
    }

    /// <summary>
    /// Each invariant the project breaks, in the order above, with its violations, once each is held on its own; what
    /// one threw is reported into the project's sink, as <see cref="Report"/> reports it.
    /// </summary>
    public static IReadOnlyList<Held> Broken(Project project)
    {
        var held = Hold(project);
        Report(held, project);
        return [.. held.Where(rule => rule.Violations.Count > 0)];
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
            return new(invariant, found, thrown);
        }
    }
}
