using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Layout;
using CkLang.Compiler.ToMir;

namespace CkLang.Compiler.Driver;

/// <summary>
/// A project that type-checked over its HIR, with what the checker settled and the layout of every type it stores.
/// </summary>
public sealed record CheckedProject(Project Project, CheckedProgram Program, Layouts Layouts, HirFn Entry)
{
    /// <summary>
    /// Type-checks and lays out a project parsed against <paramref name="stdlib"/>. Every refusal the resolver and the
    /// checker report is thrown at once, in source order: one alone as itself, several together. A step that stops on a
    /// refusal reported already, while none is, is a defect of the checker, and throws.
    /// </summary>
    public static CheckedProject Load(Project project, Stdlib stdlib)
    {
        var hir = project.Hir;
        var refusals = new List<Diagnostic>();
        var checking = Checking.Begin(hir, hir.Stdlib.First(unit => unit.Span.File == stdlib.TypesUnit.File), Project.ConfigName);
        foreach (var step in checking.Steps())
        {
            try
            {
                step.Run();
            }
            catch (DiagnosticException refused)
            {
                refusals.Add(refused.Diagnostic);
                checking.Refused(step);
            }
            catch (ReportedRefusal stopped)
            {
                if (refusals.Count == 0 && project.Refusals.Count == 0)
                {
                    throw new InvalidOperationException("a step stopped on a refusal reported already, and none is reported", stopped);
                }

                checking.Refused(step);
            }
        }

        var program = checking.End();
        Refuse(hir, [.. project.Refusals.Where(resolved => !refusals.Any(checkedOne => Same(checkedOne, resolved))), .. refusals]);
        var entry = hir.Files.Where(file => file.Module.Name.Text == Project.EntryModule).SelectMany(file => file.Items).OfType<HirFn>()
            .First(fn => fn.Name.Text == Project.EntryFunction);
        return new CheckedProject(project, program!, Layouts.Of(program!), entry);
    }

    /// <summary>
    /// Whether <paramref name="checkedOne"/>, the checker's, refuses what <paramref name="resolved"/>, the resolver's,
    /// refuses: a name at the very place, which the checker refuses by the types the resolver did not know, and so says
    /// more of.
    /// </summary>
    private static bool Same(Diagnostic checkedOne, Diagnostic resolved) =>
        checkedOne.Source == resolved.Source && checkedOne.Span.Start == resolved.Span.Start;

    /// <summary>Throws <paramref name="refusals"/>, in the order of the files of <paramref name="hir"/> and then of their text; nothing when there is none.</summary>
    private static void Refuse(HirProgram hir, List<Diagnostic> refusals)
    {
        var files = hir.Roots.Select(root => root.Span.File).ToList();
        var ordered = refusals.Distinct().Select((refusal, index) => (refusal, index))
            .OrderBy(entry => files.IndexOf(entry.refusal.Source) is var at && at >= 0 ? at : files.Count)
            .ThenBy(entry => entry.refusal.Span.Start)
            .ThenBy(entry => entry.index)
            .Select(entry => new DiagnosticException(entry.refusal))
            .ToList();
        if (ordered is [var one])
        {
            throw one;
        }

        if (ordered.Count > 0)
        {
            throw new AggregateException(ordered);
        }
    }

    /// <summary>
    /// The layout lines `ckc memory` prints: every record, data type, local and function frame, or the record, data
    /// type, local or function named <paramref name="subject"/>. The frames are the MIR builder's, so `memory` refuses
    /// what the MIR builder refuses. They are built first: the builder reaches the instances of generic data the
    /// records list.
    /// </summary>
    public IReadOnlyList<string> Memory(string? subject)
    {
        var report = new LayoutReport(Layouts);
        List<string> frames = [.. MirBuilder.Frames(Program, Layouts, Entry)
            .Where(each => subject is null || each.Name.Name == subject)
            .Select(each => report.Frame(each.Name.Name, (each.Name.Instance ?? 0) + 1, each.Frame))];
        return [.. report.Lines(Program, subject), .. frames];
    }
}
