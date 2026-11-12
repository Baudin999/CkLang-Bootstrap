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
    /// Every function proven, then held to the rule the facts after a call rest on: the destination's type holds every
    /// word its callee may return. One it does not hold is a compiler bug. Each function is marked in
    /// <paramref name="sink"/> as the one worked on while it is proven. Then what each requires of its callers is judged
    /// at every call. Each claim of arithmetic that stays is warned of in <paramref name="sink"/>, and each narrowing
    /// that stays refused there, which stops the pipeline.
    /// </summary>
    public static Proven Run(MirProgram program, ErrorSink sink)
    {
        var proven = program.Functions.Select(function => sink.Within(function.Source, () => FunctionProofs.Prove(function, program.Functions, program.Types, sink))).ToList();
        foreach (var each in proven)
        {
            foreach (var site in each.Sites)
            {
                Returned(each.Function, site, proven[site.Call.Callee.Index], sink);
            }
        }

        var judged = Requirements.Judge(proven, program.Entry);
        var proofs = new List<Proof>();
        foreach (var proof in proven.SelectMany(each => each.Proofs))
        {
            proofs.Add(proof with { Required = judged.Required.Contains(proof.Check), Met = judged.Met.Contains(proof.Check) });
        }

        var unmet = judged.Meetings.Where(meeting => meeting.Meets == Meets.Unmet).ToList();
        Warnings.Report(proofs, unmet, sink);
        Narrowings.Refuse(proofs, unmet, sink);
        var functions = proven.Select(each => Unchecked(each.Function, judged.Met)).ToList();
        return new Proven(program with { Functions = functions }, proofs, judged.Requirements, judged.Meetings);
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
            + $"known only in {returned.Lo} to {returned.Hi}, which its destination's type does not hold"));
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
