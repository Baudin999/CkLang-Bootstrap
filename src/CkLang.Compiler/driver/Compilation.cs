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
/// The whole pipeline: load, check, build the MIR from the HIR, convert its closures, prove what its checks claim, cut
/// the code the proofs show never runs, inline its calls and fold its constants, lower it to LIR, emit x86 assembly,
/// assemble and link. Every step from the MIR to the LIR starts at every root of the project at once, so each function
/// is proven and lowered once, whichever roots reach it; a binary then starts at one root. Each step after the check
/// answers null when a phase refuses the program, its refusal reported into the project's sink.
/// </summary>
public static class Compilation
{
    /// <summary>
    /// Every stage that reports into the sink, as far as the lowering into LIR, from every root: what `ckc check` runs.
    /// A build goes on from it, so both print the same reports from the same sink.
    /// </summary>
    public static IrProgram? Check(CheckedProject project) => Lower(project)?.Lir;

    /// <summary>
    /// The LIR of <paramref name="project"/> from every root, lowered from its MIR once the proofs have run, the code
    /// they show never runs is cut, every stop at an await is lowered by <see cref="Pausing"/> and, when the project <see cref="CheckedProject.Optimises"/>, the optimisations have
    /// rewritten the proven program, with the table of the types it names: the one lowering a binary is emitted from
    /// and `ckc memory` reports. The cut runs in every compile, as the proofs' removal of a check they prove does: a
    /// function's own frame holds no code that never runs. An optimisation runs after the proofs, which check the
    /// program as it is written, calls and all, so it never changes what the compiler tells the user.
    /// </summary>
    public static Lowering? Lower(CheckedProject project)
    {
        var types = new TypeTableBuilder(project.Program.Records);
        if (Prove(project, types) is not { } proven)
        {
            return null;
        }

        var decided = project.Clock.Measure(PhaseNames.Decide, () => Boundary.Run(project.Sink, () => SourceRule.Held(Deciding.Run(proven.Program), project.Sink)));
        if (decided is null)
        {
            return null;
        }

        var paused = SourceRule.Held(Pausing.Run(decided, types.Define), project.Sink);
        var program = paused;
        if (project.Optimises)
        {
            var optimised = project.Clock.Measure(PhaseNames.Optimise, () => Boundary.Run(project.Sink, () => Optimised(paused, project.Sink)));
            if (optimised is null)
            {
                return null;
            }

            program = optimised;
        }

        var lir = project.Clock.Measure(PhaseNames.Lir, () => Boundary.Run(project.Sink, () => Lowered(program, project.Sink)));
        if (lir is null)
        {
            return null;
        }

        return new Lowering(types, lir);
    }

    /// <summary>
    /// The proven and decided <paramref name="program"/> with its calls inlined, then what only the MIR knows folded,
    /// then cut to the functions its roots still reach, each node leading back to its source: a branch that becomes
    /// constant once a call is inlined folds too.
    /// </summary>
    private static MirProgram Optimised(MirProgram program, ErrorSink sink)
    {
        var inlined = SourceRule.Held(Inlining.Run(program), sink);
        var folded = SourceRule.Held(Folding.Run(inlined), sink);
        return ReachedFunctions.Of(folded);
    }

    private static IrProgram Lowered(MirProgram program, ErrorSink sink)
    {
        var lowered = LirBuilder.Lower(program, sink);
        return SourceRule.Held(lowered, sink);
    }

    /// <summary>The assembly of the binary whose run starts at <paramref name="root"/>, one of the roots of <paramref name="lir"/>, the LIR of <paramref name="project"/>.</summary>
    public static EmittedAssembly? EmitAssembly(CheckedProject project, IrProgram lir, HirFn root)
    {
        var binary = Binaries.From(lir, lir.Roots[project.Roots.ToList().IndexOf(root)]);
        return project.Clock.Measure(PhaseNames.Emit, () => Boundary.Run(project.Sink, () => X86Emitter.Emit(binary, project.Sink)));
    }

    /// <summary>
    /// The assembly `ckc build` links for the binary that starts at <paramref name="root"/>, one of the project's roots,
    /// from the same <see cref="EmitAssembly"/> call over <paramref name="lowering"/>, the project's; or, when
    /// <paramref name="function"/> is named, only the text of each function of that name the binary holds. Null when
    /// the program does not emit, or the binary holds no code for that name, and why is in the sink.
    /// </summary>
    public static string? Assembly(CheckedProject project, Lowering lowering, HirFn root, string? function)
    {
        var lir = lowering.Lir;
        if (EmitAssembly(project, lir, root) is not { } assembly)
        {
            return null;
        }

        if (function is null)
        {
            return assembly.Text;
        }

        var held = lir.Functions.Where(each => each.Name == function && assembly.Holds(each.Symbol)).ToList();
        if (held.Count == 0)
        {
            project.Sink.Report($"the binary of {project.Project.Directory} holds no code for `{function}`: it is inlined into its callers, no run from main reaches it, or the project does not declare it", ErrorCodes.FunctionNotFound);
            return null;
        }

        return string.Concat(held.Select(each => assembly.Of(each.Symbol)));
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

        return toolchain.Link(assembly.Text, output, project.Sink, project.Clock) is not null;
    }

    /// <summary>
    /// The lines `ckc flow` prints: one per claim a check makes, proven, failing and answered without a check, or checked
    /// at run time; one per requirement a function puts on its callers; and one per call and requirement of its callee,
    /// how the call meets it.
    /// </summary>
    public static IReadOnlyList<string>? Flow(CheckedProject project)
    {
        var table = new TypeTableBuilder(project.Program.Records);
        if (Prove(project, table) is not { } proven)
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

    private static Proven? Prove(CheckedProject project, TypeTableBuilder types) => Boundary.Run(project.Sink, () => Proved(project, types));

    /// <summary>The MIR of <paramref name="project"/>, each type taking its id from <paramref name="types"/>, with the proofs of what its checks claim.</summary>
    private static Proven Proved(CheckedProject project, TypeTableBuilder types)
    {
        var mir = project.Clock.Measure(PhaseNames.Mir, () => Mir(project.Program, project.Roots, project.Project.Functions, types, project.Sink));
        return project.Clock.Measure(PhaseNames.Proofs, () => Proving.Run(mir, project.Sink));
    }

    /// <summary>
    /// The MIR of <paramref name="program"/>, whose runs start at <paramref name="roots"/>, `main` first, each type
    /// taking its id from <paramref name="types"/>: built from the HIR, every door a literal goes through opened while
    /// compiling, then every closure spread into the words it carries, each node of each leading back to its source.
    /// </summary>
    private static MirProgram Mir(CheckedProgram program, IReadOnlyList<HirFn> roots, FunctionNames names, TypeTableBuilder types, ErrorSink sink)
    {
        var built = SourceRule.Held(MirBuilder.Build(program, roots, names, types, sink), sink);
        var opened = SourceRule.Held(Doors.Run(built, sink), sink);
        return SourceRule.Held(ClosureConversion.Run(opened), sink);
    }
}
