using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The MIR pass that proves what the program's checks claim, between the MIR builder and the lowering to LIR. A check
/// whose claim the facts before it prove on every path is removed, and its proof recorded; any other check stays and
/// runs. It never claims more than it proves: when in doubt, the check stays. Every claim of arithmetic that stays is
/// a warning, as <see cref="Warnings"/> says, and every narrowing that stays a refusal, as <see cref="Narrowings"/> says.
/// </summary>
public static class Proving
{
    /// <summary>
    /// Every function proven, then held to the rule the facts after a call rest on: the destination's type holds every
    /// word its callee may return. One it does not hold is a compiler bug. Each function is marked in
    /// <paramref name="sink"/> as the one worked on while it is proven. Each claim of arithmetic that stays is warned
    /// of in <paramref name="sink"/>, and each narrowing that stays refused there, which stops the pipeline.
    /// </summary>
    public static Proven Run(MirProgram program, ErrorSink sink)
    {
        var proven = program.Functions.Select(function => sink.Within(function.Source, () => FunctionProofs.Prove(function, program.Functions, program.Types, sink))).ToList();
        foreach (var (function, (callee, takes)) in proven.SelectMany(each => each.Calls.Select(call => (each.Function, call))))
        {
            if (proven[callee.Index].Returns is { } returned && !returned.Inside(takes))
            {
                sink.Within(function.Source, () => throw new InvalidOperationException(
                    $"compiler bug: {function.Name.Label} takes a result of {proven[callee.Index].Function.Name.Label} "
                    + $"known only in {returned.Lo} to {returned.Hi}, which its destination's type does not hold"));
            }
        }

        var proofs = proven.SelectMany(each => each.Proofs).ToList();
        Warnings.Report(proofs, sink);
        Narrowings.Refuse(proofs, sink);
        return new Proven(program with { Functions = [.. proven.Select(each => each.Function)] }, proofs);
    }
}
