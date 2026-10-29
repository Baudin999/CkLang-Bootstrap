using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;
using CkLang.Compiler.Resolve;

namespace CkLang.Compiler.Driver;

/// <summary>
/// A project directory: `project.ck` and every other `.ck` file beside it, parsed, and the HIR of this compile, built
/// from the parse of the stdlib's units and of these files before anything is checked. The entry is `fn main` in
/// `mod Main`. A `config.&lt;env&gt;.ck` file is no module: it chooses the providers of one environment, and the build
/// reads the one of <see cref="Environment"/>.
/// </summary>
public sealed class Project
{
    public const string EntryModule = "Main";

    public const string EntryFunction = "main";

    /// <summary>The environment every build resolves its effects in. No flag chooses another yet.</summary>
    public const string Environment = "dev";

    private const string Manifest = "project.ck";

    private const string SourceExtension = ".ck";

    private const string ConfigPrefix = "config.";

    private Project(string directory, HirProgram hir, ErrorSink sink)
    {
        Directory = directory;
        Hir = hir;
        Sink = sink;
        NameResolver.Resolve(hir, sink);
        Refusals = sink.Diagnostics;
    }

    public static string ConfigName => ConfigPrefix + Environment + SourceExtension;

    public string Directory { get; }

    /// <summary>
    /// The HIR of this compile: the stdlib's units, the project's files and its config file, built for it alone, with
    /// every name resolved.
    /// </summary>
    public HirProgram Hir { get; }

    /// <summary>The sink every phase of this compile reports into.</summary>
    public ErrorSink Sink { get; }

    /// <summary>
    /// What the sink held once every name of <see cref="Hir"/> was resolved, in source order: the names the resolver
    /// refused, which name nothing or which a table holds twice. The check reports into the same sink after them.
    /// </summary>
    public IReadOnlyList<Diagnostic> Refusals { get; }

    public static bool IsConfig(string path) => System.IO.Path.GetFileName(path).StartsWith(ConfigPrefix, StringComparison.Ordinal);

    /// <summary>Loads and parses the project in <paramref name="directory"/>, its files read into the map of <paramref name="sink"/>. Null when it is refused.</summary>
    public static Project? Load(string directory, Stdlib stdlib, ErrorSink sink) =>
        Load(SourceTree.Disk(directory, sink.Map) ?? throw new CompilerException($"{directory} is not a directory"), stdlib, sink);

    /// <summary>
    /// Loads and parses a project with the operators the stdlib declares, builds its HIR and resolves its names, each
    /// refusal reported into <paramref name="sink"/>. Null when a file does not parse, which stops the load at its first
    /// refusal, or when the HIR builder refuses: no HIR is resolved then. A project the resolver refuses names of is
    /// loaded, for the check to go on from.
    /// </summary>
    public static Project? Load(SourceTree tree, Stdlib stdlib, ErrorSink sink)
    {
        var directory = tree.Root;
        if (tree.Read(Manifest) is null)
        {
            throw new CompilerException($"{directory} has no {Manifest}, so it is not a project");
        }

        var files = new List<SourceFile>();
        foreach (var file in tree.Files.Where(file => file.Path.EndsWith(SourceExtension, StringComparison.Ordinal) && !IsConfig(file.Path)))
        {
            if (stdlib.Parse(file, sink) is not { } parsed)
            {
                return null;
            }

            files.Add(parsed);
        }

        if (!files.Where(file => file.Module.Name.Text == EntryModule).SelectMany(file => file.Items.OfType<FnDecl>())
            .Any(fn => fn.Name.Text == EntryFunction))
        {
            throw new CompilerException($"{directory} has no `fn {EntryFunction}` in `mod {EntryModule}`, so it has no entry");
        }

        var read = tree.Read(ConfigName);
        var config = read is null ? null : stdlib.ParseConfig(read, sink);
        if (read is not null && config is null)
        {
            return null;
        }

        return Boundary.Run(sink, () => HirBuilder.Build(stdlib.Units, files, stdlib.OperatorTable, config, sink) is var hir && !sink.Failed
            ? new Project(directory, hir, sink)
            : null);
    }
}
