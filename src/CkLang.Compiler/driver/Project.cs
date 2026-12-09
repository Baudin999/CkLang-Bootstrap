using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;
using CkLang.Compiler.Resolve;

namespace CkLang.Compiler.Driver;

/// <summary>
/// A project directory: `project.ck` and every other `.ck` file beside it or in its folders, and every `.ckh` file, a
/// module's header, parsed, and the HIR of this compile, built from the parse of the stdlib's units and of these files
/// before anything is checked. The entry is `fn main` in `mod Main`. A `config.&lt;env&gt;.ck` file is no module: it
/// chooses the providers of one environment, and the build reads the one of <see cref="Environment"/>.
/// </summary>
public sealed class Project
{
    /// <summary>The environment every build resolves its effects in. No flag chooses another yet.</summary>
    public const string Environment = "dev";

    private const string Manifest = "project.ck";

    private const string SourceExtension = ".ck";

    private const string HeaderExtension = ".ckh";

    private const string ConfigPrefix = "config.";

    /// <summary>Whether <paramref name="path"/> is a file the one parser reads: a `.ck` file or a `.ckh` header.</summary>
    public static bool IsParsed(string path)
    {
        if (path.EndsWith(HeaderExtension, StringComparison.Ordinal))
        {
            return true;
        }

        return path.EndsWith(SourceExtension, StringComparison.Ordinal);
    }

    private Project(string directory, HirProgram hir, HirFn main, HirFile types, LexerRules rules, ErrorSink sink, PhaseClock clock, IReadOnlyList<Diagnostic> refusals)
    {
        Directory = directory;
        Hir = hir;
        Main = main;
        Types = types;
        Rules = rules;
        Sink = sink;
        Clock = clock;
        Refusals = refusals;
    }

    public static string ConfigName => ConfigPrefix + Environment + SourceExtension;

    public string Directory { get; }

    /// <summary>
    /// The HIR of this compile: the stdlib's units, the project's files and its config file, built for it alone, with
    /// every name resolved.
    /// </summary>
    public HirProgram Hir { get; }

    /// <summary>The entry, `fn main` of `mod Main`, as <see cref="Hir"/> holds it, found once by <see cref="EntryPoint"/>.</summary>
    public HirFn Main { get; }

    /// <summary>Types.ck as <see cref="Hir"/> holds it, the unit that declares the types every program needs.</summary>
    public HirFile Types { get; }

    /// <summary>How every file but Operators.ck was lexed: the structural glyphs and the operators the stdlib declares.</summary>
    public LexerRules Rules { get; }

    /// <summary>The sink every phase of this compile reports into.</summary>
    public ErrorSink Sink { get; }

    /// <summary>The clock every phase of this compile reports its time to.</summary>
    public PhaseClock Clock { get; }

    /// <summary>
    /// What the sink held once every name of <see cref="Hir"/> was resolved, in source order: the names the resolver
    /// refused, which name nothing or which a table holds twice. The check reports into the same sink after them.
    /// </summary>
    public IReadOnlyList<Diagnostic> Refusals { get; }

    /// <summary>Whether <paramref name="directory"/> holds a project: a directory with a `project.ck`.</summary>
    public static bool IsProject(string directory) => File.Exists(System.IO.Path.Combine(directory, Manifest));

    public static bool IsConfig(string path) => System.IO.Path.GetFileName(path).StartsWith(ConfigPrefix, StringComparison.Ordinal);

    /// <summary>Loads and parses the project in <paramref name="directory"/>, its files read into the map of <paramref name="sink"/>. Null when it is refused.</summary>
    public static Project? Load(string directory, Stdlib stdlib, ErrorSink sink, PhaseClock clock) =>
        Boundary.Run(sink, () => LoadDirectory(directory, stdlib, sink, clock));

    private static Project? LoadDirectory(string directory, Stdlib stdlib, ErrorSink sink, PhaseClock clock)
    {
        var tree = SourceTree.Disk(directory, sink.Map, SearchOption.AllDirectories);
        if (tree is null)
        {
            return Missing(sink, $"{directory} is not a directory", ErrorCodes.ProjectNotFound);
        }

        return Load(tree, stdlib, sink, clock);
    }

    /// <summary>
    /// Loads and parses a project with the operators the stdlib declares, builds its HIR and resolves its names, each
    /// refusal reported into <paramref name="sink"/>. Null when a file does not parse, which stops the load at its
    /// first refusal, or when the HIR builder refuses: no HIR is resolved then. Null too when the resolver refuses the
    /// stdlib: no program is read over it. A project the resolver refuses names of is loaded, for the check to go on
    /// from. A tree with no manifest or no entry is no project, reported so.
    /// </summary>
    public static Project? Load(SourceTree tree, Stdlib stdlib, ErrorSink sink, PhaseClock clock) =>
        Boundary.Run(sink, () => Loaded(tree, stdlib, sink, clock));

    private static Project? Loaded(SourceTree tree, Stdlib stdlib, ErrorSink sink, PhaseClock clock)
    {
        var directory = tree.Root;
        if (!tree.Holds(Manifest))
        {
            return Missing(sink, $"{directory} has no {Manifest}, so it is not a project", ErrorCodes.ProjectManifestMissing);
        }

        var parsing = clock.Measure(PhaseNames.ParseProject, () => ParseFiles(tree, stdlib, sink));
        if (parsing is not var (headers, sources))
        {
            return null;
        }

        var manifest = sources.First(file => file.File.Folders.Count == 0 && System.IO.Path.GetFileName(file.File.Path) == Manifest);

        var read = tree.Read(ConfigName);
        var config = read is null ? null : clock.Measure(PhaseNames.ParseProject, () => stdlib.ParseConfig(read, sink));
        if (read is not null && config is null)
        {
            return null;
        }

        var hir = clock.Measure(PhaseNames.BuildHir, () => HirBuilder.Build(stdlib.Units, headers, sources, manifest, stdlib.OperatorTable, config, sink));
        if (sink.Failed)
        {
            return null;
        }

        var types = hir.Stdlib.First(unit => unit.Span.File == stdlib.TypesUnit.File);
        if (!clock.Measure(PhaseNames.Resolve, () => NameResolver.Resolve(hir, types, sink)))
        {
            return null;
        }

        if (EntryPoint.Find(hir) is not { } main)
        {
            return Missing(sink, $"{directory} has no `fn {EntryPoint.Function}` in `mod {EntryPoint.Module}`, so it has no entry", ErrorCodes.ProjectEntryMissing);
        }

        return new Project(directory, hir, main, types, stdlib.Rules, sink, clock, sink.Diagnostics);
    }

    /// <summary>
    /// The files of <paramref name="tree"/> that are programs, parsed by the one parser: the headers, and the `.ck`
    /// files but the config file, which stands at the root. Null when one is refused, which stops at the first.
    /// </summary>
    private static (List<SourceFile> Headers, List<SourceFile> Sources)? ParseFiles(SourceTree tree, Stdlib stdlib, ErrorSink sink)
    {
        var headers = new List<SourceFile>();
        var sources = new List<SourceFile>();
        foreach (var file in tree.Files)
        {
            var header = file.Path.EndsWith(HeaderExtension, StringComparison.Ordinal);
            var config = file.Folders.Count == 0 && IsConfig(file.Path);
            var source = file.Path.EndsWith(SourceExtension, StringComparison.Ordinal) && !config;
            if (!header && !source)
            {
                continue;
            }

            if (stdlib.Parse(file, sink) is not { } parsed)
            {
                return null;
            }

            if (header)
            {
                headers.Add(parsed);
            }
            else
            {
                sources.Add(parsed);
            }
        }

        return (headers, sources);
    }

    /// <summary>Reports <paramref name="message"/>, an error with no place in a source file known by <paramref name="code"/>, and answers no project.</summary>
    private static Project? Missing(ErrorSink sink, string message, string code)
    {
        sink.Report(message, code);
        return null;
    }
}
