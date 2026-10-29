using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The MIR pass that proves what the program's checks claim, between the MIR builder and the lowering to LIR. A check
/// whose claim the facts before it prove on every path is removed, and its proof recorded; any other check stays and
/// runs. It never claims more than it proves: when in doubt, the check stays.
/// </summary>
public static class Proving
{
    /// <summary>
    /// Every function proven, then held to the rule the facts after a call rest on: the destination's type holds every
    /// word its callee may return. One it does not hold is a compiler bug. Each function is marked in
    /// <paramref name="sink"/> as the one worked on while it is proven.
    /// </summary>
    public static Proven Run(MirProgram program, ErrorSink sink)
    {
        var proven = program.Functions.Select(function =>
        {
            sink.Working(function.Source);
            return FunctionProofs.Prove(function, program.Functions, program.Types);
        }).ToList();
        sink.Working(null);
        foreach (var (function, (callee, takes)) in proven.SelectMany(each => each.Calls.Select(call => (each.Function, call))))
        {
            if (proven[callee.Index].Returns is { } returned && !returned.Inside(takes))
            {
                throw new InvalidOperationException($"compiler bug: {function.Name.Name} takes a result of {proven[callee.Index].Function.Name.Name} "
                    + $"known only in {returned.Lo} to {returned.Hi}, which its destination's type does not hold");
            }
        }

        return new Proven(program with { Functions = [.. proven.Select(each => each.Function)] }, [.. proven.SelectMany(each => each.Proofs)]);
    }
}
