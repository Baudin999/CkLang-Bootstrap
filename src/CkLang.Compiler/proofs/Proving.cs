using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The MIR pass that proves what the program's checks claim, between the MIR builder and the lowering to LIR. A check
/// whose claim the facts before it prove on every path is removed, and its proof recorded; a claim its function cannot
/// prove whose value reads a parameter is judged at each call, as <see cref="Requirements"/> says, and its check is
/// removed when every call proves it; any other check stays and runs. It never claims more than it proves: when in
/// doubt, the check stays. Every claim of arithmetic that stays is a warning, as <see cref="Warnings"/> says, and so is
/// every written arm of an `if` or a `match` the facts show never runs; every narrowing that stays is a refusal, as
/// <see cref="Narrowings"/> says, and so is every call whose callee, run on the words it passes, fails a claim.
/// </summary>
public static class Proving
{
    /// <summary>
    /// Every function proven, each after the functions it calls, the call graph's components callees' first as
    /// <see cref="Cycles"/> gives them, so its facts carry what each callee that answers a Bool proves of its
    /// parameters on each answer, and its terms each callee's result term; a callee on a call cycle with it that is not
    /// proven yet carries neither. Each function is marked in <paramref name="sink"/> as the one worked on while it is
    /// proven. Then each is held to the rule the facts after a call rest on: the destination's type holds every word
    /// its callee may return. One it does not hold is a compiler bug. Then what each requires of its callers is judged
    /// at every call. Each claim of arithmetic that stays is warned of in <paramref name="sink"/>, and each narrowing
    /// that stays, and each call that raises whenever it runs, refused there, which stops the pipeline.
    /// </summary>
    public static Proven Run(MirProgram program, ErrorSink sink)
    {
        var functions = program.Functions;
        var proving = new ProvenFunction?[functions.Count];
        var guards = new Implication<int>?[functions.Count];
        var results = new Term?[functions.Count];
        var callees = new Callees(functions, guards, results);
        var runner = new Runner(program);
        var indices = Enumerable.Range(0, functions.Count).ToList();
        var components = Cycles.Of(indices, index => functions[index].Calls.Select(call => call.Callee.Index));
        foreach (var index in components.SelectMany(component => component))
        {
            var function = functions[index];
            var each = sink.Within(function.Source, () => FunctionProofs.Prove(function, callees, runner, sink));
            proving[index] = each;
            guards[index] = each.Guard;
            results[index] = each.Result;
        }

        var proven = proving.Select(each => each ?? throw new InvalidOperationException("compiler bug: a function is never proven")).ToList();
        foreach (var each in proven)
        {
            foreach (var site in each.Sites)
            {
                Returned(each.Function, site, proven[site.Call.Callee.Index], sink);
            }
        }

        var judged = Requirements.Judge(proven, program.Roots);
        var proofs = new List<Proof>();
        foreach (var proof in proven.SelectMany(each => each.Proofs))
        {
            proofs.Add(proof with { Required = judged.Required.Contains(proof.Check), Met = judged.Met.Contains(proof.Check) });
        }

        var unmet = judged.Meetings.Where(meeting => meeting.Meets == Meets.Unmet).ToList();
        Warnings.Report(proofs, unmet, sink);
        Warnings.Dead(proven, sink);
        var failing = judged.Meetings.Where(meeting => meeting.Meets == Meets.Fails).ToList();
        Narrowings.Refuse(proofs, unmet, failing, sink);
        var bare = proven.Select(each => Unchecked(each.Function, judged.Met)).ToList();
        return new Proven(program with { Functions = bare }, proofs, judged.Requirements, judged.Meetings);
    }

    /// <summary>
    /// <paramref name="function"/>'s call at <paramref name="site"/> takes the result of <paramref name="callee"/> into a
    /// destination whose type holds every word the callee may return, or it is a compiler bug.
    /// </summary>
    private static void Returned(MirFunction function, CallSite site, ProvenFunction callee, ErrorSink sink)
    {
        if (site.Takes is not { } takes || callee.Returns is not { } returned || returned.Inside(takes))
        {
            return;
        }

        sink.Within(function.Source, () => throw new InvalidOperationException(
            $"compiler bug: {function.Name.Label} takes a result of {callee.Function.Name.Label} "
            + $"known only in {returned}, which its destination's type does not hold"));
    }

    /// <summary><paramref name="function"/> with the check of each claim in <paramref name="met"/>, which every call proves, removed.</summary>
    private static MirFunction Unchecked(MirFunction function, IReadOnlySet<MirStatement> met)
    {
        var blocks = new List<MirBlock>();
        foreach (var block in function.Blocks)
        {
            var kept = new List<MirStatement>();
            foreach (var statement in block.Statements)
            {
                if (!met.Contains(statement))
                {
                    kept.Add(statement);
                }
                else if (FunctionProofs.Unchecked(statement) is { } bare)
                {
                    kept.Add(bare);
                }
            }

            blocks.Add(block with { Statements = kept });
        }

        return function with { Blocks = blocks };
    }
}
