using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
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
    /// <summary>`main`, the first root, which `ckc build` and `ckc run` start at.</summary>
    public HirFn Main => Roots[0];

    /// <summary>Every test of the project's files, in source order, each the root of a run of its own.</summary>
    public IReadOnlyList<HirFn> Tests => [.. Roots.Skip(1)];

    /// <summary>The sink every phase of this compile reports into.</summary>
    public ErrorSink Sink => Project.Sink;

    /// <summary>The clock every phase of this compile reports its time to.</summary>
    public PhaseClock Clock => Project.Clock;

    /// <summary>
    /// Type-checks a project parsed against <paramref name="stdlib"/>, every refusal reported into the project's sink
    /// after the resolver's. Null when the resolver or the check refused.
    /// </summary>
    public static CheckedProject? Load(Project project, Stdlib stdlib)
    {
        var hir = project.Hir;
        var sink = project.Sink;
        var roots = RootsOf(hir);
        var program = project.Clock.Measure(PhaseNames.Check, () => Boundary.Run(sink, () => Checked(project, stdlib, roots)));
        if (program is null || sink.Failed)
        {
            return null;
        }

        return new CheckedProject(project, program, roots);
    }

    /// <summary>The roots of <paramref name="hir"/>: `fn main` of `mod Main`, then every test of its files, in source order.</summary>
    private static IReadOnlyList<HirFn> RootsOf(HirProgram hir)
    {
        var functions = hir.Files.SelectMany(file => file.Items.OfType<HirFn>().Select(fn => (file.Module, Fn: fn))).ToList();
        var main = functions.First(each => each.Module.Name.Text == Project.EntryModule && each.Fn.Name.Text == Project.EntryFunction && !each.Fn.Test);
        return [main.Fn, .. functions.Where(each => each.Fn.Test).Select(each => each.Fn)];
    }

    private static CheckedProgram? Checked(Project project, Stdlib stdlib, IReadOnlyList<HirFn> roots)
    {
        var hir = project.Hir;
        var typesUnit = hir.Stdlib.First(unit => unit.Span.File == stdlib.TypesUnit.File);
        var checking = Checking.Begin(hir, typesUnit, Project.ConfigName, roots, project.Sink);
        return Check(checking, project.Sink);
    }

    /// <summary>
    /// Runs every step of <paramref name="checking"/>, each marked as worked on at the tree it reads. A step that stops
    /// on a refusal is abandoned, and the pass goes on with the next. A step that stops on a refusal reported already,
    /// while the sink holds none, is a defect of the checker. Answers what the pass settled, or null when a fatal step refused.
    /// </summary>
    private static CheckedProgram? Check(Checking checking, ErrorSink sink)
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
    /// <paramref name="root"/> builds. Null when the lowering into LIR refuses the program, its refusal reported into
    /// the sink.
    /// </summary>
    public MemoryMap? Memory(HirFn root, string? subject) => LayoutReport.Map(Program, Roots, root, subject, Sink);

    /// <summary>
    /// The label of the instance of `main` the run that starts at <paramref name="root"/> calls: a test's calls `main`
    /// mocked when the calls below main reach a mock, as `main.mocked`; the run `main` starts at holds no mock.
    /// </summary>
    public string MainLabel(HirFn root)
    {
        var instance = FunctionInstance.Of(Main) with { Mocked = root.Test && Program.Calls.ReachesMock(Main) };
        return new FunctionNames(Program.Hir, Main).Of(instance).Label;
    }
}
