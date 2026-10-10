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

    private Project(string directory, IReadOnlyList<SourceFile> files, FnDecl entry, ConfigFile? config, HirProgram hir)
    {
        Directory = directory;
        Files = files;
        Entry = entry;
        Config = config;
        Hir = hir;
        Refusals = NameResolver.Resolve(hir);
    }

    public static string ConfigName => ConfigPrefix + Environment + SourceExtension;

    public string Directory { get; }

    public IReadOnlyList<SourceFile> Files { get; }

    public FnDecl Entry { get; }

    public ConfigFile? Config { get; }

    /// <summary>
    /// The HIR of this compile: the stdlib's units, <see cref="Files"/> and <see cref="Config"/>, built for it alone, with
    /// every name resolved.
    /// </summary>
    public HirProgram Hir { get; }

    /// <summary>
    /// What the resolver refused in <see cref="Hir"/>: names that name nothing, or that a table holds twice. The checker
    /// still reads the AST and refuses each by itself, so no compile stops here yet.
    /// </summary>
    public IReadOnlyList<Diagnostic> Refusals { get; }

    public static bool IsConfig(string path) => System.IO.Path.GetFileName(path).StartsWith(ConfigPrefix, StringComparison.Ordinal);

    /// <summary>Loads and parses the project in <paramref name="directory"/>. Throws at the first error.</summary>
    public static Project Load(string directory, Stdlib stdlib) =>
        Load(SourceTree.Disk(directory) ?? throw new CompilerException($"{directory} is not a directory"), stdlib);

    /// <summary>Loads and parses a project with the operators the stdlib declares. Throws at the first error.</summary>
    public static Project Load(SourceTree tree, Stdlib stdlib)
    {
        var directory = tree.Root;
        if (tree.Read(Manifest) is null)
        {
            throw new CompilerException($"{directory} has no {Manifest}, so it is not a project");
        }

        var files = tree.Files
            .Where(file => file.Path.EndsWith(SourceExtension, StringComparison.Ordinal) && !IsConfig(file.Path))
            .Select(stdlib.Parse)
            .ToList();
        var entry = files
            .Where(file => file.Module.Name.Text == EntryModule)
            .SelectMany(file => file.Kinds.Fns)
            .FirstOrDefault(fn => fn.Name.Text == EntryFunction)
            ?? throw new CompilerException(
                $"{directory} has no `fn {EntryFunction}` in `mod {EntryModule}`, so it has no entry");
        var read = tree.Read(ConfigName);
        var config = read is null ? null : stdlib.ParseConfig(read);
        return new Project(directory, files, entry, config, HirBuilder.Build(stdlib.Units, files, stdlib.OperatorTable, config));
    }
}
