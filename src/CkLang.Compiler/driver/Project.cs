using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;
using CkLang.Compiler.Resolve;
using CkLang.Compiler.ToMir;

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

    private Project(SourceTree tree, CompiledStdlib stdlib, HirProgram hir, HirFn main, FunctionNames functions, ErrorSink sink, PhaseClock clock,
        IReadOnlyList<Diagnostic> refusals)
    {
        Directory = tree.Root;
        Name = tree.Name;
        Stdlib = stdlib;
        Hir = hir;
        Main = main;
        Functions = functions;
        Sink = sink;
        Clock = clock;
        Refusals = refusals;
    }

    public static string ConfigName => ConfigPrefix + Environment + SourceExtension;

    public string Directory { get; }

    /// <summary>The path of the file named <paramref name="name"/> in the project, as `Game/Net/Bla.ck`: its identity in the map.</summary>
    public string PathOf(string name) => SourceTree.PathOf(Directory, name);

    /// <summary>The project's name, the last folder of its directory, which its binary is named by.</summary>
    public string Name { get; }

    /// <summary>The stdlib compiled once, which this compile's HIR extends.</summary>
    public CompiledStdlib Stdlib { get; }

    /// <summary>
    /// The HIR of this compile: the project's files and its environment, built for it alone over the stdlib's, with
    /// every name resolved.
    /// </summary>
    public HirProgram Hir { get; }

    /// <summary>The entry, `fn main` of `mod Main`, as <see cref="Hir"/> holds it, found once by <see cref="EntryPoint"/>.</summary>
    public HirFn Main { get; }

    /// <summary>The name of every function of <see cref="Hir"/>, the stdlib's among them, which labels each instance a compile makes.</summary>
    public FunctionNames Functions { get; }

    /// <summary>How every file but Operators.ck was lexed: the structural glyphs and the operators the stdlib declares.</summary>
    public LexerRules Rules => Stdlib.Parsed.Rules;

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

    /// <summary>
    /// Loads and parses the project in <paramref name="directory"/>, read from <paramref name="within"/> when it is
    /// relative, its files read into the map of <paramref name="sink"/>. Null when it is refused.
    /// </summary>
    public static Project? Load(string directory, string within, CompiledStdlib stdlib, ErrorSink sink, PhaseClock clock) =>
        Boundary.Run(sink, () => LoadDirectory(directory, within, stdlib, sink, clock));

    private static Project? LoadDirectory(string directory, string within, CompiledStdlib stdlib, ErrorSink sink, PhaseClock clock)
    {
        var tree = SourceTree.Disk(directory, within, sink.Map, SearchOption.AllDirectories);
        if (tree is null)
        {
            return Missing(sink, $"{directory} is not a directory", ErrorCodes.ProjectNotFound);
        }

        return Load(tree, stdlib, sink, clock);
    }

    /// <summary>
    /// Loads and parses a project with the operators the stdlib declares, builds its HIR over the stdlib's and resolves
    /// its names, each refusal reported into <paramref name="sink"/>. Null when a file does not parse, which stops the
    /// load at its first refusal, or when the HIR builder refuses: no HIR is resolved then. Null too when the resolver
    /// refused the stdlib: no program is read over it. A project the resolver refuses names of is loaded, for the check
    /// to go on from. A tree with no manifest or no entry is no project, reported so.
    /// </summary>
    public static Project? Load(SourceTree tree, CompiledStdlib stdlib, ErrorSink sink, PhaseClock clock) =>
        Boundary.Run(sink, () => Loaded(tree, stdlib, sink, clock));

    private static Project? Loaded(SourceTree tree, CompiledStdlib stdlib, ErrorSink sink, PhaseClock clock)
    {
        var directory = tree.Root;
        if (!tree.Holds(Manifest))
        {
            return Missing(sink, $"{directory} has no {Manifest}, so it is not a project", ErrorCodes.ProjectManifestMissing);
        }

        if (stdlib.Resolved is not { } resolved)
        {
            return null;
        }

        var parsed = stdlib.Parsed;
        var parsing = clock.Measure(PhaseNames.ParseProject, () => ParseFiles(tree, parsed, sink));
        if (parsing is not var (headers, sources, manifest))
        {
            return null;
        }

        var read = tree.Read(ConfigName);
        var config = read is null ? null : clock.Measure(PhaseNames.ParseProject, () => parsed.ParseConfig(read, sink));
        if (read is not null && config is null)
        {
            return null;
        }

        var built = sink.Count;
        var hir = clock.Measure(PhaseNames.BuildHir,
            () => HirBuilder.Project(stdlib.Hir, parsed.Units, headers, sources, manifest, parsed.OperatorTable, config, sink));
        if (sink.FailedSince(built))
        {
            return null;
        }

        clock.Measure(PhaseNames.Resolve, () => NameResolver.Project(hir, resolved.Names, sink));

        if (EntryPoint.Find(hir) is not { } main)
        {
            return Missing(sink, $"{directory} has no `fn {EntryPoint.Function}` in `mod {EntryPoint.Module}`, so it has no entry", ErrorCodes.ProjectEntryMissing);
        }

        var functions = new FunctionNames(resolved.Functions, hir, main);
        return new Project(tree, stdlib, hir, main, functions, sink, clock, sink.Diagnostics);
    }

    /// <summary>
    /// The files of <paramref name="tree"/> that are programs, parsed by the one parser: the headers, and the `.ck`
    /// files but the config file, which stands at the root, the manifest among them, which stands at the root too and
    /// which the caller found the tree holds. Null when one is refused, which stops at the first.
    /// </summary>
    private static (List<SourceFile> Headers, List<SourceFile> Sources, SourceFile Manifest)? ParseFiles(SourceTree tree, Stdlib stdlib, ErrorSink sink)
    {
        var headers = new List<SourceFile>();
        var sources = new List<SourceFile>();
        SourceFile? manifest = null;
        foreach (var file in tree.Files)
        {
            var header = file.Path.EndsWith(HeaderExtension, StringComparison.Ordinal);
            var config = file.Folders.Count == 0 && IsConfig(file.Path);
            var manifests = file.Folders.Count == 0 && System.IO.Path.GetFileName(file.Path) == Manifest;
            var source = file.Path.EndsWith(SourceExtension, StringComparison.Ordinal) && !config;
            if (!header && !source)
            {
                continue;
            }

            if (stdlib.Parse(file, sink) is not { } parsed)
            {
                return null;
            }

            if (manifests)
            {
                manifest = parsed;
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

        if (manifest is null)
        {
            throw new InvalidOperationException($"the project holds {Manifest}, and its files hold none at the root");
        }

        return (headers, sources, manifest);
    }

    /// <summary>Reports <paramref name="message"/>, an error with no place in a source file known by <paramref name="code"/>, and answers no project.</summary>
    private static Project? Missing(ErrorSink sink, string message, string code)
    {
        sink.Report(message, code);
        return null;
    }
}
