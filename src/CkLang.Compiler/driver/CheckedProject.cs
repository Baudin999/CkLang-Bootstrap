using CkLang.Compiler.Checker;
using CkLang.Compiler.Emitters.X86;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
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
    private const string NoFunction = "the place names no function";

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

    /// <summary>
    /// The port the config writes for the host its web actors answer HTTP through, as the check read its literal; null
    /// when it writes none, as a project of no web actor.
    /// </summary>
    public int? Port
    {
        get
        {
            var port = Project.Hir.Config?.Value.Fields.FirstOrDefault(written => written.Name.Text == ConfigDesugaring.PortField);
            if (port?.Value is not HirInteger literal)
            {
                return null;
            }

            return (int?)Program.Read(literal.Value);
        }
    }

    /// <summary>The sink every phase of this compile reports into.</summary>
    public ErrorSink Sink => Project.Sink;

    /// <summary>The clock every phase of this compile reports its time to.</summary>
    public PhaseClock Clock => Project.Clock;

    /// <summary>
    /// Type-checks <paramref name="project"/> over the stdlib's check, every refusal reported into its sink after the
    /// resolver's. Null when the resolver or the check refused, and when the stdlib's check stopped on a fatal refusal:
    /// no program is checked over it.
    /// </summary>
    public static CheckedProject? Load(Project project)
    {
        var sink = project.Sink;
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
        var check = new ProjectCheck(stdlib, project.Hir, Project.ConfigName, roots, project.Sink);
        CheckSteps.Run(check.Pass, check.Steps(), project.Sink);
        return check.Settled();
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
    /// The memory of what the source names at <paramref name="line"/> and <paramref name="column"/> of the file named
    /// <paramref name="file"/> in the project, as <see cref="MemoryMap.DeclaredAt"/> finds it in the map of every entry:
    /// of the declaration a name written there refers to, or else of the declaration that holds the place. Null when a
    /// type it names lies past the reach, its refusal reported into the sink.
    /// </summary>
    public MemoryMap? MemoryAt(Lowering lowering, HirFn root, string file, int line, int column)
    {
        if (Memory(lowering, root, null) is not { } map)
        {
            return null;
        }

        if (SubjectAt(Project.PathOf(file), line, column) is not { } at)
        {
            return map.Nothing;
        }

        return map.DeclaredAt(Sink.Map, at);
    }

    /// <summary>
    /// The code <paramref name="assembly"/>, the binary emitted from <paramref name="lowering"/>, holds for the function
    /// the source names at <paramref name="line"/> and <paramref name="column"/> of the file named <paramref
    /// name="file"/> in the project, found as <see cref="MemoryAt"/> finds its frame: the function or the lambda a name
    /// written there refers to, or else the innermost one that holds the place. Every instance of a generic one is
    /// there. A function the lowering holds no code for, one the compiler inlined into its callers or no run reaches,
    /// is missing, and so is one the lowering holds but the run the binary starts never reaches.
    /// </summary>
    public FunctionCode AssemblyAt(Lowering lowering, EmittedAssembly assembly, string file, int line, int column)
    {
        if (SubjectAt(Project.PathOf(file), line, column) is not { } at)
        {
            return FunctionCode.Without(string.Empty, NoFunction);
        }

        var lowered = at.Innermost(lowering.Lir.Functions, function => Sink.Map.Resolve(function.Source));
        if (lowered.Count == 0)
        {
            return Unlowered(at);
        }

        return FunctionCode.Of(lowered, assembly);
    }

    /// <summary>
    /// The code <paramref name="assembly"/>, the binary emitted from <paramref name="lowering"/>, holds for each
    /// function named <paramref name="name"/>: missing when the lowering holds none of that name, one the compiler
    /// inlined into its callers or no run reaches or the project does not declare, and when the run the binary starts
    /// never reaches one it holds.
    /// </summary>
    public static FunctionCode AssemblyNamed(Lowering lowering, EmittedAssembly assembly, string name)
    {
        var named = lowering.Lir.Functions.Where(function => function.Name == name).ToList();
        if (named.Count == 0)
        {
            return FunctionCode.Without(string.Empty, $"the binary holds no code for `{name}`: it is inlined into its callers, no run reaches it, or the project does not declare it");
        }

        return FunctionCode.Of(named, assembly);
    }

    /// <summary>
    /// Why the binary holds no code for the function declared around <paramref name="at"/>, which the lowering holds
    /// none for: the compiler inlined it, or no run reaches it; or that no function is declared there.
    /// </summary>
    private FunctionCode Unlowered(SourcePlace at)
    {
        if (FileAt(at.File.Path) is not { } file)
        {
            return FunctionCode.Without(string.Empty, NoFunction);
        }

        var declared = at.Innermost(file.Nodes.OfType<HirFn>(), function => new SourcePlace(function.Span.File, function.Span.Span));
        if (declared.Count == 0)
        {
            return FunctionCode.Without(string.Empty, NoFunction);
        }

        var label = LayoutReport.Label(Project.Functions.Of(declared[0], null).Label);
        return FunctionCode.Without(label, $"the binary holds no code of its own for {label}: the compiler inlined it into its callers, or no run reaches it");
    }

    /// <summary>
    /// The place a reader asks of at <paramref name="line"/> and <paramref name="column"/> of the file at <paramref
    /// name="path"/>: the name of the declaration the name written there refers to, as <see cref="NamedAt"/> finds it,
    /// or the place itself when no name written there refers to one. Null when the project holds no file at the path,
    /// or the place lies outside its text.
    /// </summary>
    private SourcePlace? SubjectAt(string path, int line, int column)
    {
        if (FileAt(path) is not { } file)
        {
            return null;
        }

        var text = file.Span.File;
        if (text.Offset(line, column) is not { } offset)
        {
            return null;
        }

        if (NamedAt.Of(file, offset) is { } declared)
        {
            return new SourcePlace(declared.Node.Span.File, declared.Name.Span);
        }

        return new SourcePlace(text, new TextSpan(offset, offset));
    }

    /// <summary>The file of the project at <paramref name="path"/>, or null when it holds none there.</summary>
    private HirFile? FileAt(string path) => Project.Hir.Files.FirstOrDefault(each => each.Span.File.Path == path);

    /// <summary>
    /// The label of the instance of `main` the run that starts at <paramref name="root"/> calls: a test's calls `main`
    /// mocked when the calls below main reach a mock, as `main.mocked`; the run `main` starts at holds no mock.
    /// </summary>
    public string MainLabel(HirFn root) => Project.Functions.Of(Program.Calls.InRunOf(Main, root)).Label;
}
