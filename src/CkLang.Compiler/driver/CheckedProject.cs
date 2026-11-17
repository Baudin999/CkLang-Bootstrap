using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Driver;

/// <summary>A project that type-checked over its HIR, with what the checker settled and the function it starts at.</summary>
public sealed record CheckedProject(Project Project, CheckedProgram Program, HirFn Entry)
{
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
        var entry = hir.Files.Where(file => file.Module.Name.Text == Project.EntryModule).SelectMany(file => file.Items).OfType<HirFn>()
            .First(fn => fn.Name.Text == Project.EntryFunction);
        var program = project.Clock.Measure(PhaseNames.Check, () => Boundary.Run(sink, () => Checked(project, stdlib, entry)));
        if (program is null || sink.Failed)
        {
            return null;
        }

        return new CheckedProject(project, program, entry);
    }

    private static CheckedProgram? Checked(Project project, Stdlib stdlib, HirFn entry)
    {
        var hir = project.Hir;
        var typesUnit = hir.Stdlib.First(unit => unit.Span.File == stdlib.TypesUnit.File);
        var checking = Checking.Begin(hir, typesUnit, Project.ConfigName, entry, project.Sink);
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
    /// type, local or function named <paramref name="subject"/>, and the stack the functions build. Null when the
    /// lowering into LIR refuses the program, its refusal reported into the sink.
    /// </summary>
    public MemoryMap? Memory(string? subject) => LayoutReport.Map(Program, Entry, subject, Sink);
}
