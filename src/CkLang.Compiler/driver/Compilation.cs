using CkLang.Compiler.Emitters.X86;
using CkLang.Compiler.Proofs;
using CkLang.Compiler.ToLir;
using CkLang.Compiler.ToMir;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The whole pipeline: load, check, build the MIR from the HIR, prove what its checks claim, lower it to LIR, emit x86
/// assembly, assemble and link. Each step after the check answers null when the MIR builder refuses a node it does not
/// lower yet, its refusal reported into the project's sink.
/// </summary>
public static class Compilation
{
    public static string? EmitAssembly(CheckedProject project) =>
        Prove(project) is { } proven ? Boundary.Run(project.Sink, () => X86Emitter.Emit(LirBuilder.Lower(proven.Program, project.Sink), project.Sink)) : null;

    /// <summary>Links the program into <paramref name="output"/>; false when it does not lower, and nothing is linked.</summary>
    public static bool Build(CheckedProject project, Toolchain toolchain, string output)
    {
        if (EmitAssembly(project) is not { } assembly)
        {
            return false;
        }

        toolchain.Link(assembly, output);
        return true;
    }

    /// <summary>The lines `ckc flow` prints: one per claim a check makes, proven or checked at run time.</summary>
    public static IReadOnlyList<string>? Flow(CheckedProject project) =>
        Prove(project) is { } proven ? [.. proven.Proofs.Select(proof => ProofText.Line(proof, proven.Program.Types))] : null;

    private static Proven? Prove(CheckedProject project) =>
        Boundary.Run(project.Sink, () => Proving.Run(MirBuilder.Build(project.Program, project.Entry, project.Sink), project.Sink));
}
