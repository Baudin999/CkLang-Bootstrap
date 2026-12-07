using CkLang.Compiler.Checker;
using CkLang.Compiler.Emitters.X86;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;
using CkLang.Compiler.Proofs;
using CkLang.Compiler.ToLir;
using CkLang.Compiler.ToMir;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The whole pipeline: load, check, build the MIR from the HIR, convert its closures, prove what its checks claim,
/// lower it to LIR, emit x86 assembly, assemble and link. Every step from the MIR to the LIR starts at every root of
/// the project at once, so each function is proven and lowered once, whichever roots reach it; a binary then starts at
/// one root. Each step after the check answers null when a phase refuses the program, its refusal reported into the
/// project's sink.
/// </summary>
public static class Compilation
{
    /// <summary>
    /// Every stage that reports into the sink, as far as the lowering into LIR, from every root: what `ckc check` runs.
    /// A build goes on from it, so both print the same reports from the same sink.
    /// </summary>
    public static IrProgram? Check(CheckedProject project)
    {
        if (Prove(project) is not { } proven)
        {
            return null;
        }

        return project.Clock.Measure(PhaseNames.Lir, () => Boundary.Run(project.Sink, () => Lowered(proven, project.Sink)));
    }

    private static IrProgram Lowered(Proven proven, ErrorSink sink)
    {
        var lowered = LirBuilder.Lower(proven.Program, sink);
        return SourceRule.Held(lowered, sink);
    }

    /// <summary>The assembly of the binary whose run starts at <paramref name="root"/>, one of the roots of <paramref name="lir"/>, the LIR of <paramref name="project"/>.</summary>
    public static string? EmitAssembly(CheckedProject project, IrProgram lir, HirFn root)
    {
        var binary = Binaries.From(lir, lir.Roots[project.Roots.ToList().IndexOf(root)]);
        return project.Clock.Measure(PhaseNames.Emit, () => Boundary.Run(project.Sink, () => X86Emitter.Emit(binary, project.Sink)));
    }

    /// <summary>
    /// Links the binary whose run starts at <paramref name="root"/>, one of the project's roots, into
    /// <paramref name="output"/>; false when the program does not lower or does not link, and why is in the sink.
    /// </summary>
    public static bool Build(CheckedProject project, HirFn root, Toolchain toolchain, string output)
    {
        if (Check(project) is not { } lir)
        {
            return false;
        }

        return Link(project, lir, root, toolchain, output);
    }

    /// <summary>
    /// Links the binary whose run starts at <paramref name="root"/>, one of the roots of <paramref name="lir"/>, the
    /// LIR <see cref="Check"/> answered for <paramref name="project"/>, into <paramref name="output"/>; false when it
    /// does not link, and why is in the sink.
    /// </summary>
    public static bool Link(CheckedProject project, IrProgram lir, HirFn root, Toolchain toolchain, string output)
    {
        if (EmitAssembly(project, lir, root) is not { } assembly)
        {
            return false;
        }

        return toolchain.Link(assembly, output, project.Sink) is not null;
    }

    /// <summary>
    /// The lines `ckc flow` prints: one per claim a check makes, proven, failing and answered without a check, or checked
    /// at run time; one per requirement a function puts on its callers; and one per call and requirement of its callee,
    /// how the call meets it.
    /// </summary>
    public static IReadOnlyList<string>? Flow(CheckedProject project)
    {
        if (Prove(project) is not { } proven)
        {
            return null;
        }

        var types = proven.Program.Types;
        var lines = new List<string>();
        lines.AddRange(proven.Proofs.Select(proof => ProofText.Line(proof, types, project.Sink)));
        lines.AddRange(proven.Requirements.Select(requirement => ProofText.Line(requirement, types, project.Sink)));
        lines.AddRange(proven.Meetings.Select(meeting => ProofText.Line(meeting, types, project.Sink)));
        return lines;
    }

    private static Proven? Prove(CheckedProject project) => Boundary.Run(project.Sink, () => Proved(project));

    /// <summary>The MIR of <paramref name="project"/>, its types in a table of their own, with the proofs of what its checks claim.</summary>
    private static Proven Proved(CheckedProject project)
    {
        var types = new TypeTableBuilder(project.Program.Records);
        var mir = project.Clock.Measure(PhaseNames.Mir, () => Mir(project.Program, project.Roots, types, project.Sink));
        return project.Clock.Measure(PhaseNames.Proofs, () => Proving.Run(mir, project.Sink));
    }

    /// <summary>
    /// The MIR of <paramref name="program"/>, whose runs start at <paramref name="roots"/>, `main` first, each type
    /// taking its id from <paramref name="types"/>: built from the HIR, then every closure spread into the words it
    /// carries, each node of both leading back to its source.
    /// </summary>
    public static MirProgram Mir(CheckedProgram program, IReadOnlyList<HirFn> roots, TypeTableBuilder types, ErrorSink sink)
    {
        var built = SourceRule.Held(MirBuilder.Build(program, roots, types, sink), sink);
        return SourceRule.Held(ClosureConversion.Run(built), sink);
    }
}
