using CkLang.Compiler.Checker;
using CkLang.Compiler.Flow;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Lowering;

namespace CkLang.Compiler.Driver;

/// <summary>
/// A project that type-checked over its HIR, with what the checker settled, how each call lowers, and the layout of
/// every type it stores.
/// </summary>
public sealed record CheckedProject(Project Project, CheckedProgram Program, IReadOnlyDictionary<CallSite, CallDecision> Flow,
    Layouts Layouts, HirFn Entry)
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
        return new CheckedProject(project, program!, CallFlow.Plan(program!), Layouts.Of(program!), entry);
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

    private readonly Lazy<Specializations> _lowered = new(() => ProgramLowering.Specialize(Project.Hir.Files, Entry, Program, Flow, Layouts));

    /// <summary>
    /// The entry lowered, and every specialization the wrapped calls it reaches enter, once per load and only when a
    /// verb past `check` first asks. A lowering refusal is kept, so every later verb sees the same one.
    /// </summary>
    public Specializations Lowered => _lowered.Value;

    /// <summary>The program as IR, its functions' regions placed in the image.</summary>
    public IrProgram Lower() => ProgramLowering.Lower(Lowered, Project.EntryModule, Project.EntryFunction);

    /// <summary>
    /// The layout lines `ckc memory` prints: every record, local, function region and the image, or the record, local
    /// or function named <paramref name="subject"/>.
    /// </summary>
    public IReadOnlyList<string> Memory(string? subject) => [.. new LayoutReport(Layouts).Lines(Program, Lower().Image, subject)];

    /// <summary>
    /// The lines `ckc flow` prints: one per call site, how it lowers and why. Flow decides that a call wraps; a wrapped
    /// call names the specializations lowering made it enter, which only exist once its binding's places do. After the
    /// calls, one line per arm's `where` per specialisation says whether its test holds there. It lowers even a
    /// program without a call, so `flow` refuses what lowering refuses.
    /// </summary>
    public IReadOnlyList<string> Calls()
    {
        var lowered = Lowered;
        return [.. Program.Calls.Sites.Select(site => Flow[site].Line(lowered.Entered(site))), .. TestFlow.Lines(Program)];
    }
}
