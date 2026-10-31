using CkLang.Compiler.Emitters.X86;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Proofs;
using CkLang.Compiler.ToLir;
using CkLang.Compiler.ToMir;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The whole pipeline: load, check, build the MIR from the HIR, prove what its checks claim, lower it to LIR, emit x86
/// assembly, assemble and link. Each step after the check answers null when a phase refuses the program, its refusal
/// reported into the project's sink.
/// </summary>
public static class Compilation
{
    /// <summary>
    /// Every stage that reports into the sink, as far as the lowering into LIR: what `ckc check` runs. The build goes on
    /// from it, so both print the same reports from the same sink.
    /// </summary>
    public static IrProgram? Check(CheckedProject project) =>
        Prove(project) is { } proven ? Boundary.Run(project.Sink, () => SourceRule.Held(LirBuilder.Lower(proven.Program, project.Sink), project.Sink)) : null;

    public static string? EmitAssembly(CheckedProject project) =>
        Check(project) is { } lir ? Boundary.Run(project.Sink, () => X86Emitter.Emit(lir, project.Sink)) : null;

    /// <summary>Links the program into <paramref name="output"/>; false when it does not lower or does not link, and why is in the sink.</summary>
    public static bool Build(CheckedProject project, Toolchain toolchain, string output) =>
        EmitAssembly(project) is { } assembly && toolchain.Link(assembly, output, project.Sink) is not null;

    /// <summary>The lines `ckc flow` prints: one per claim a check makes, proven or checked at run time.</summary>
    public static IReadOnlyList<string>? Flow(CheckedProject project) =>
        Prove(project) is { } proven ? [.. proven.Proofs.Select(proof => ProofText.Line(proof, proven.Program.Types, project.Sink))] : null;

    private static Proven? Prove(CheckedProject project) =>
        Boundary.Run(project.Sink, () => Proving.Run(SourceRule.Held(MirBuilder.Build(project.Program, project.Entry, project.Sink), project.Sink), project.Sink));
}
