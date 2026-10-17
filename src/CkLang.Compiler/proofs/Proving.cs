using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The MIR pass that proves what the program's checks claim, between the MIR builder and the lowering to LIR. A check
/// whose claim the facts before it prove on every path is removed, and its proof recorded; any other check stays and
/// runs. It never claims more than it proves: when in doubt, the check stays.
/// </summary>
public static class Proving
{
    public static Proven Run(MirProgram program)
    {
        var proven = program.Functions.Select(FunctionProofs.Prove).ToList();
        return new Proven(program with { Functions = [.. proven.Select(each => each.Function)] }, [.. proven.SelectMany(each => each.Proofs)]);
    }
}
