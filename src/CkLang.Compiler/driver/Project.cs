using CkLang.Compiler.Checker;
using CkLang.Compiler.Flow;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Driver;

/// <summary>
/// A project directory: `project.ck` and every other `.ck` file beside it, parsed. The entry is `fn main` in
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

    private const string SourcePattern = "*" + SourceExtension;

    private const string ConfigPrefix = "config.";

    private Project(string directory, IReadOnlyList<SourceFile> files, FnDecl entry, ConfigFile? config)
    {
        Directory = directory;
        Files = files;
        Entry = entry;
        Config = config;
    }

    /// <summary>The config file of <see cref="Environment"/>, the only one a build reads.</summary>
    public static string ConfigName => ConfigPrefix + Environment + SourceExtension;

    public string Directory { get; }

    public IReadOnlyList<SourceFile> Files { get; }

    public FnDecl Entry { get; }

    /// <summary>The config file of <see cref="Environment"/>, or null when the project has none.</summary>
    public ConfigFile? Config { get; }

    /// <summary>Whether <paramref name="path"/> is a config file, which holds no module.</summary>
    public static bool IsConfig(string path) => System.IO.Path.GetFileName(path).StartsWith(ConfigPrefix, StringComparison.Ordinal);

    /// <summary>Loads and parses a project with the operators the stdlib declares. Throws at the first error.</summary>
    public static Project Load(string directory, Stdlib stdlib)
    {
        if (!System.IO.Directory.Exists(directory))
        {
            throw new CompilerException($"{directory} is not a directory");
        }

        if (!File.Exists(System.IO.Path.Combine(directory, Manifest)))
        {
            throw new CompilerException($"{directory} has no {Manifest}, so it is not a project");
        }

        var files = System.IO.Directory.GetFiles(directory, SourcePattern)
            .Where(path => !IsConfig(path))
            .Order(StringComparer.Ordinal)
            .Select(stdlib.Parse)
            .ToList();
        var entry = files
            .Where(file => file.Module.Name.Text == EntryModule)
            .SelectMany(file => file.Items.OfType<FnDecl>())
            .FirstOrDefault(fn => fn.Name.Text == EntryFunction)
            ?? throw new CompilerException(
                $"{directory} has no `fn {EntryFunction}` in `mod {EntryModule}`, so it has no entry");
        var config = System.IO.Path.Combine(directory, ConfigName);
        return new Project(directory, files, entry, File.Exists(config) ? stdlib.ParseConfig(config) : null);
    }

    /// <summary>Loads, parses, type-checks and lays out a project against the stdlib in <paramref name="stdlibDirectory"/>.</summary>
    public static CheckedProject LoadChecked(string directory, string stdlibDirectory)
    {
        var stdlib = Stdlib.Load(stdlibDirectory);
        var project = Load(directory, stdlib);
        var program = TypeChecker.Check(project.Files, stdlib.Units, stdlib.TypesUnit, stdlib.OperatorTable,
            new Configuration(ConfigName, project.Config));
        return new CheckedProject(project, program, CallFlow.Plan(program), Layouts.Of(program));
    }
}
