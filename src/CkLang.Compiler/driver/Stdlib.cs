using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The stdlib units a program needs, read from the stdlib's source tree by the one parser: every `.ck` and `.ckh` file of
/// the folder is a unit, in the ordinal order of the file names, and each is found by the module it declares, never by
/// its name or its place. Floor declares the machine leaves and the Floor functions, Types the aliases and the names of
/// String and List, Prelude the operator traits and their impls, Operators the operators, Assertions the `Assert` effect
/// and Crash its provider, Terminal the `Console` effect and StdioConsole its provider, which holds its mock, and Time
/// the `Clock` effect and MonotonicClock its provider, which holds its mock too.
/// Operators is parsed first, with the structural glyphs alone: the operators it declares decide how every other unit
/// and every program lexes and parses. One Stdlib serves many compiles, so it holds the parse alone: each compile
/// builds the HIR of these units itself.
/// </summary>
public sealed class Stdlib
{
    /// <summary>The name a stdlib unit is shown by: `stdlib/Crash.ck`, whatever directory it was read from.</summary>
    public const string Name = "stdlib";

    private const string OperatorsModule = "Operators";
    private const string TypesModule = "Types";

    private Stdlib(SourceTree tree, LexerRules rules, OperatorTable operators, IReadOnlyList<SourceFile> units, SourceFile types, IReadOnlyList<Diagnostic> reported)
    {
        Reported = reported;
        Tree = tree;
        Rules = rules;
        OperatorTable = operators;
        Units = units;
        TypesUnit = types;
    }

    /// <summary>The source tree the units were read from.</summary>
    public SourceTree Tree { get; }

    /// <summary>
    /// Every unit of the folder, in the ordinal order of the file names.
    /// </summary>
    public IReadOnlyList<SourceFile> Units { get; }

    /// <summary>The unit of `mod Types`, which declares the types every program needs, such as `Int`.</summary>
    public SourceFile TypesUnit { get; }

    /// <summary>How a program lexes: the structural glyphs and every glyph Operators.ck declares.</summary>
    public LexerRules Rules { get; }

    /// <summary>How a program's operators parse: the precedences Operators.ck declares.</summary>
    public OperatorTable OperatorTable { get; }

    /// <summary>What lexing and parsing the units reported, which a command that takes them from another reports too.</summary>
    public IReadOnlyList<Diagnostic> Reported { get; }

    /// <summary>Reports into <paramref name="sink"/>, a sink other than the one the units were parsed into, what parsing them reported.</summary>
    public void ReportTo(ErrorSink sink)
    {
        foreach (var diagnostic in Reported)
        {
            sink.Report(diagnostic);
        }
    }

    /// <summary>
    /// Reads the units from <paramref name="directory"/>, read from <paramref name="within"/> when it is relative, into
    /// the map of <paramref name="sink"/>. Null when it is no directory or a unit is refused, reported into <paramref
    /// name="sink"/>. The whole read and parse is one phase of <paramref name="clock"/>.
    /// </summary>
    public static Stdlib? Load(string directory, string within, ErrorSink sink, PhaseClock clock) =>
        clock.Measure(PhaseNames.Stdlib, () => Boundary.Run(sink, () => LoadDirectory(directory, within, sink)));

    private static Stdlib? LoadDirectory(string directory, string within, ErrorSink sink)
    {
        var tree = SourceTree.Disk(directory, within, sink.Map, SearchOption.TopDirectoryOnly, Name);
        if (tree is null)
        {
            return Missing(sink, $"the stdlib {directory} is not a directory", ErrorCodes.StdlibNotFound);
        }

        return Load(tree, sink);
    }

    /// <summary>
    /// Reads every unit of <paramref name="tree"/>, Operators first and the rest in the order of <see cref="Units"/>, so
    /// a refusal in an earlier unit sorts first. Null when the tree has no unit of `mod Operators` or of `mod Types`,
    /// or the lexer, the parser or the operator table refuses one, reported into <paramref name="sink"/>.
    /// </summary>
    public static Stdlib? Load(SourceTree tree, ErrorSink sink) => Boundary.Run(sink, () =>
    {
        var before = sink.Count;
        var files = tree.Files.ToList();
        var operatorsFile = files.FirstOrDefault(file => SourceParser.ModuleName(file, sink) == OperatorsModule);
        if (operatorsFile is null)
        {
            return Missing(sink, $"the stdlib {tree.Root} has no unit of `mod {OperatorsModule}`", ErrorCodes.StdlibUnitMissing);
        }

        var operators = SourceParser.Parse(operatorsFile, LexerRules.Structural, OperatorTable.None, sink);
        if (OperatorTable.Of(operators.Items.OfType<OperatorDecl>(), sink) is not { } table)
        {
            return null;
        }

        var rules = LexerRules.WithOperators(operators.Items.OfType<OperatorDecl>().Select(declaration => declaration.Glyph));
        var parsed = new List<SourceFile>();
        foreach (var file in files)
        {
            if (file == operatorsFile)
            {
                parsed.Add(operators);
                continue;
            }

            parsed.Add(SourceParser.Parse(file, rules, table, sink));
        }

        if (parsed.FirstOrDefault(unit => unit.Module.Name.Text == TypesModule) is not { } types)
        {
            return Missing(sink, $"the stdlib {tree.Root} has no unit of `mod {TypesModule}`", ErrorCodes.StdlibUnitMissing);
        }

        return new Stdlib(tree, rules, table, parsed, types, sink.Since(before));
    });

    /// <summary>Reports <paramref name="message"/>, an error with no place in a source file known by <paramref name="code"/>, and answers no stdlib.</summary>
    private static Stdlib? Missing(ErrorSink sink, string message, string code)
    {
        sink.Report(message, code);
        return null;
    }

    /// <summary>A program file, or null when it is refused into <paramref name="sink"/>.</summary>
    public SourceFile? Parse(SourceText file, ErrorSink sink) => Boundary.Run(sink, () => SourceParser.Parse(file, Rules, OperatorTable, sink));

    /// <summary>A config file, or null when it is refused into <paramref name="sink"/>.</summary>
    public ConfigFile? ParseConfig(SourceText file, ErrorSink sink) => Boundary.Run(sink, () => SourceParser.ParseConfig(file, Rules, OperatorTable, sink));
}
