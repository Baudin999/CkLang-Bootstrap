using CkLang.Compiler.Hir;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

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

    private static readonly (string Invariant, Func<HirProgram, Func<IdentityRule.Names>, IReadOnlyDictionary<Token, Symbol>, ErrorSink, IEnumerable<string>> Violations)[] Rules =
    [
        ("the HIR breaks its span rule", (program, _, _, _) => SpanRule.Violations(program)),
        ("the HIR breaks its slot rule", (program, _, _, _) => SlotRule.Violations(program)),
        ("the HIR breaks its identity rule", (_, names, under, sink) => IdentityRule.Violations(names(), under, sink)),
        ("the HIR breaks its owner rule", (program, _, _, sink) => OwnerRule.Violations(program, sink)),
    ];

    /// <summary>
    /// Each invariant the trees <paramref name="program"/> holds itself break or throw on, in the order above, each
    /// held on its own, its symbols printed through <paramref name="sink"/>: the stdlib's units once, for every
    /// project, and each project's own files, whose names may point at <paramref name="under"/>, the stdlib's
    /// declarations. The identity rule takes the names those trees bear from <paramref name="names"/>, asked while it
    /// is held, so a walk that throws ends that rule alone.
    /// </summary>
    public static IReadOnlyList<Held> Hold(HirProgram program, Func<IdentityRule.Names> names, IReadOnlyDictionary<Token, Symbol> under, ErrorSink sink)
    {
        var held = Rules.Select(rule => Of(rule.Invariant, () => rule.Violations(program, names, under, sink)));
        return [.. held.Where(rule => rule.Violations.Count > 0 || rule.Thrown is not null)];
    }

    /// <summary>
    /// Each invariant the project breaks, the stdlib's units it extends among it, in the order above, with its
    /// violations, each held on its own, a phase of the project's clock: the stdlib's too, held here the first time a
    /// project asks. What one threw is reported into the project's sink, a defect of the compiler with no place: an
    /// invariant holds the whole HIR, so no one node was being worked on.
    /// </summary>
    public static IReadOnlyList<Held> Broken(Project project)
    {
        var held = project.Clock.Measure(PhaseNames.Invariants, () => Every(project));
        foreach (var thrown in held.Select(rule => rule.Thrown).OfType<Exception>())
        {
            project.Sink.Report(thrown, null);
        }

        return [.. held.Where(rule => rule.Violations.Count > 0)];
    }

    /// <summary>
    /// Each invariant the stdlib's units and then <paramref name="project"/>'s own trees break or throw on.
    /// </summary>
    private static List<Held> Every(Project project)
    {
        var stdlib = project.Stdlib.Broken;
        var own = Hold(project.Hir, () => IdentityRule.Of(project.Hir), project.Stdlib.Declared, project.Sink);
        return [.. stdlib, .. own];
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
