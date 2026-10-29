using CkLang.Compiler.Emitters.X86;
using CkLang.Compiler.Proofs;
using CkLang.Compiler.ToLir;
using CkLang.Compiler.ToMir;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The whole pipeline: load, check, build the MIR from the HIR, prove what its checks claim, lower it to LIR, emit x86
/// assembly, assemble and link.
/// </summary>
public static class Compilation
{
    public static string EmitAssembly(CheckedProject project) => X86Emitter.Emit(LirBuilder.Lower(Prove(project).Program));

    public static void Build(CheckedProject project, Toolchain toolchain, string output) =>
        toolchain.Link(EmitAssembly(project), output);

    /// <summary>The lines `ckc flow` prints: one per claim a check makes, proven or checked at run time.</summary>
    public static IReadOnlyList<string> Flow(CheckedProject project)
    {
        var proven = Prove(project);
        return [.. proven.Proofs.Select(proof => ProofText.Line(proof, proven.Program.Types))];
    }

    private static Proven Prove(CheckedProject project) => Proving.Run(MirBuilder.Build(project.Program, project.Entry));
}
