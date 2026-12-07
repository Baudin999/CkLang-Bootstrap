using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The MIR pass that proves what the program's checks claim, between the MIR builder and the lowering to LIR. A check
/// whose claim the facts before it prove on every path is removed, and its proof recorded; a claim its function cannot
/// prove from its parameters alone is judged at each call, as <see cref="Requirements"/> says, and its check is removed
/// when every call proves it; any other check stays and runs. It never claims more than it proves: when in doubt, the
/// check stays. Every claim of arithmetic that stays is a warning, as <see cref="Warnings"/> says, and every narrowing
/// that stays a refusal, as <see cref="Narrowings"/> says.
/// </summary>
public static class Proving
{
    /// <summary>
    /// Every function proven, each after the functions it calls, so its facts carry what each callee that answers a
    /// Bool proves of its parameters on each answer, and its terms each callee's result term; a callee on a call cycle
    /// with it is proven after it, and carries neither. Each function is marked in <paramref name="sink"/> as the one
    /// worked on while it is proven. Then each is held to the rule the facts after a call rest on: the destination's
    /// type holds every word its callee may return. One it does not hold is a compiler bug. Then what each requires of its callers is judged
    /// at every call. Each claim of arithmetic that stays is warned of in <paramref name="sink"/>, and each narrowing
    /// that stays refused there, which stops the pipeline.
    /// </summary>
    public static Proven Run(MirProgram program, ErrorSink sink)
    {
        var functions = program.Functions;
        var proving = new ProvenFunction?[functions.Count];
        var guards = new Guard?[functions.Count];
        var results = new Term?[functions.Count];
        var callees = new Callees(functions, guards, results);
        foreach (var index in CalleesFirst(functions))
        {
            var function = functions[index];
            var each = sink.Within(function.Source, () => FunctionProofs.Prove(function, callees, program.Statics, program.Types, sink));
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
        Narrowings.Refuse(proofs, unmet, sink);
        var bare = proven.Select(each => Unchecked(each.Function, judged.Met)).ToList();
        return new Proven(program with { Functions = bare }, proofs, judged.Requirements, judged.Meetings);
    }

    /// <summary>
    /// The index of each of <paramref name="functions"/>, each after every function it calls, but one that is still
    /// waiting for it, which lies on a call cycle with it: the order a walk depth first along the calls leaves them in.
    /// </summary>
    private static List<int> CalleesFirst(IReadOnlyList<MirFunction> functions)
    {
        var order = new List<int>();
        var entered = new bool[functions.Count];
        for (var root = 0; root < functions.Count; root++)
        {
            if (entered[root])
            {
                continue;
            }

            entered[root] = true;
            var walk = new Stack<(int Function, IEnumerator<int> Callees)>();
            walk.Push((root, Callees(functions[root]).GetEnumerator()));
            while (walk.TryPeek(out var top))
            {
                if (!top.Callees.MoveNext())
                {
                    order.Add(top.Function);
                    walk.Pop();
                    continue;
                }

                var callee = top.Callees.Current;
                if (!entered[callee])
                {
                    entered[callee] = true;
                    walk.Push((callee, Callees(functions[callee]).GetEnumerator()));
                }
            }
        }

        return order;
    }

    /// <summary>The index of the callee of each call <paramref name="function"/> makes.</summary>
    private static IEnumerable<int> Callees(MirFunction function) =>
        function.Blocks.Select(block => block.Terminator).OfType<MirCall>().Select(call => call.Callee.Index);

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
