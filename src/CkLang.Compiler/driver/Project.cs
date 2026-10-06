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
/// `mod Main`.
/// </summary>
public sealed class Project
{
    public const string EntryModule = "Main";

    public const string EntryFunction = "main";

    private const string Manifest = "project.ck";

    private const string SourcePattern = "*.ck";

    private Project(string directory, IReadOnlyList<SourceFile> files, FnDecl entry)
    {
        Directory = directory;
        Files = files;
        Entry = entry;
    }

    public string Directory { get; }

    public IReadOnlyList<SourceFile> Files { get; }

    public FnDecl Entry { get; }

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
            .Order(StringComparer.Ordinal)
            .Select(stdlib.Parse)
            .ToList();
        var entry = files
            .Where(file => file.Module.Name.Text == EntryModule)
            .SelectMany(file => file.Items.OfType<FnDecl>())
            .FirstOrDefault(fn => fn.Name.Text == EntryFunction)
            ?? throw new CompilerException(
                $"{directory} has no `fn {EntryFunction}` in `mod {EntryModule}`, so it has no entry");
        return new Project(directory, files, entry);
    }

    /// <summary>Loads, parses, type-checks and lays out a project against the stdlib in <paramref name="stdlibDirectory"/>.</summary>
    public static CheckedProject LoadChecked(string directory, string stdlibDirectory)
    {
        var stdlib = Stdlib.Load(stdlibDirectory);
        var project = Load(directory, stdlib);
        var program = TypeChecker.Check(project.Files, stdlib.Units, stdlib.TypesUnit, stdlib.OperatorTable);
        return new CheckedProject(project, program, CallFlow.Plan(program.Calls), Layouts.Of(program));
    }
}
