using CkLang.Compiler.Checker;
using CkLang.Compiler.Flow;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Lowering;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Driver;

/// <summary>
/// A project that type-checked, with what the checker found, how each call lowers, and the layout of every type it
/// stores.
/// </summary>
public sealed record CheckedProject(Project Project, CheckedProgram Program, IReadOnlyDictionary<CallSite, CallDecision> Flow,
    Layouts Layouts)
{
    /// <summary>Loads, parses, type-checks and lays out a project against the stdlib in <paramref name="stdlibDirectory"/>.</summary>
    public static CheckedProject Load(string directory, string stdlibDirectory)
    {
        var stdlib = Stdlib.Load(stdlibDirectory);
        var project = Project.Load(directory, stdlib);
        var program = TypeChecker.Check(project.Files, stdlib.Units, stdlib.TypesUnit, stdlib.OperatorTable,
            new Configuration(Project.ConfigName, project.Config));
        return new CheckedProject(project, program, CallFlow.Plan(program), Layouts.Of(program));
    }

    /// <summary>The entry lowered, and every specialization the wrapped calls it reaches enter, once per load.</summary>
    public Specializations Lowered { get; } = ProgramLowering.Specialize(Project.Files, Project.Entry, Program, Flow, Layouts);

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
    /// calls, one line per arm's `where` per specialisation says whether its test holds there.
    /// </summary>
    public IReadOnlyList<string> Calls() =>
        [.. Program.Calls.Sites.Select(site => Flow[site].Line(Lowered.Entered(site))), .. TestFlow.Lines(Program)];
}
