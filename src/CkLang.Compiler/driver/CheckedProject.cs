using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.ToMir;

namespace CkLang.Compiler.Driver;

/// <summary>
/// A project that type-checked over its HIR, with what the checker settled and its roots: `main`, then every test of
/// its files in source order, each the start of a run of its own, which no call reaches. The pipeline after the check
/// starts at every root at once, so a function every root reaches is one function, proven and lowered once; a binary
/// starts at one root and holds only what that root reaches, so the program `main` starts at holds no test.
/// </summary>
public sealed record CheckedProject(Project Project, CheckedProgram Program, IReadOnlyList<HirFn> Roots)
{
    /// <summary>
    /// Whether the compile runs the optimisation passes on the proven MIR, inlining among them: the one option every
    /// verb's compile reads in <see cref="Compilation.Lower"/>. Every compile does but a compiler test that does not ask
    /// for them: a test of a fundamental speaks of each function's own frame, never of what an optimisation decided.
    /// </summary>
    public bool Optimises { get; init; } = true;

    /// <summary>`main`, the first root, which `ckc build` and `ckc run` start at.</summary>
    public HirFn Main => Roots[0];

    /// <summary>Every test of the project's files, in source order, each the root of a run of its own.</summary>
    public IReadOnlyList<HirFn> Tests => [.. Roots.Skip(1)];

    /// <summary>The sink every phase of this compile reports into.</summary>
    public ErrorSink Sink => Project.Sink;

    /// <summary>The clock every phase of this compile reports its time to.</summary>
    public PhaseClock Clock => Project.Clock;

    /// <summary>
    /// Type-checks <paramref name="project"/> over the stdlib's check, every refusal reported into its sink after the
    /// resolver's, what checking the stdlib reported first. Null when the resolver or the check refused, and when the
    /// stdlib's check stopped on a fatal refusal: no program is checked over it.
    /// </summary>
    public static CheckedProject? Load(Project project)
    {
        var sink = project.Sink;
        project.Stdlib.ReportChecked(sink);
        if (project.Stdlib.Checked is not { } stdlib)
        {
            return null;
        }

        var roots = RootsOf(project);
        var program = project.Clock.Measure(PhaseNames.Check, () => Boundary.Run(sink, () => Checked(stdlib, project, roots)));
        if (program is null || sink.Failed)
        {
            return null;
        }

        return new CheckedProject(project, program, roots);
    }

    /// <summary>The roots of <paramref name="project"/>: its `main`, then every test of its `.ck` files, in source order.</summary>
    private static IReadOnlyList<HirFn> RootsOf(Project project)
    {
        var tests = project.Hir.Sources.SelectMany(file => file.Items.OfType<HirFn>()).Where(fn => fn.Test);
        return [project.Main, .. tests];
    }

    private static CheckedProgram? Checked(CheckedStdlib stdlib, Project project, IReadOnlyList<HirFn> roots)
    {
        var checking = Checking.Project(stdlib, project.Hir, project.Rules, Project.ConfigName, roots, project.Sink);
        return Check(checking, project.Sink);
    }

    /// <summary>
    /// Runs every step of <paramref name="checking"/>, each marked as worked on at the tree it reads. A step that stops
    /// on a refusal is abandoned, and the pass goes on with the next. A step that stops on a refusal reported already,
    /// while the sink holds none, is a defect of the checker. Answers what a project's pass settled, or null when a
    /// fatal step refused or the pass is the stdlib's, whose <see cref="Checking.Settled"/> answers what it settled.
    /// </summary>
    public static CheckedProgram? Check(Checking checking, ErrorSink sink)
    {
        foreach (var step in checking.Steps())
        {
            var outer = sink.Working;
            try
            {
                sink.Within(step.Tree?.Id, step.Run);
            }
            catch (ReportedRefusal stopped)
            {
                sink.Restore(outer);
                if (!sink.Failed)
                {
                    throw new InvalidOperationException("a step stopped on a refusal reported already, and none is reported", stopped);
                }

                checking.Refused(step);
            }
        }

        return checking.End();
    }

    /// <summary>
    /// The memory `ckc memory` prints and draws: every record, data type, local and function frame, or the record, data
    /// type, local or function named <paramref name="subject"/>, and the stack the run that starts at
    /// <paramref name="root"/> builds, the frames and the stack those of <paramref name="lowering"/>, which
    /// <see cref="Compilation.Lower"/> answered for this project. Null when a type it names lies past the reach, its
    /// refusal reported into the sink.
    /// </summary>
    public MemoryMap? Memory(Lowering lowering, HirFn root, string? subject) => LayoutReport.Map(this, lowering, root, subject);

    /// <summary>
    /// The label of the instance of `main` the run that starts at <paramref name="root"/> calls: a test's calls `main`
    /// mocked when the calls below main reach a mock, as `main.mocked`; the run `main` starts at holds no mock.
    /// </summary>
    public string MainLabel(HirFn root) => new FunctionNames(Program.Hir, Main).Of(Program.Calls.InRunOf(Main, root)).Label;
}
