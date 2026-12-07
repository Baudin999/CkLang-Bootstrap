using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The stdlib units a program needs, read from the stdlib's source tree by the one parser: Floor.ckh for the machine
/// leaves and the Floor functions, Types.ck for the aliases and the names of String and List, Prelude.ck for the
/// operator traits and their impls, Operators.ck for the operators, Assertions.ck for the `Assert` effect and Crash.ck
/// for its provider, Terminal.ck for the `Console` effect and StdioConsole.ck for its provider, which holds its mock.
/// Operators.ck is parsed first, with the structural glyphs alone: the operators it declares decide
/// how every other unit and every program lexes and parses. One Stdlib serves many compiles, so it holds the parse
/// alone: each compile builds the HIR of these units itself.
/// </summary>
public sealed class Stdlib
{
    private const string Floor = "Floor.ckh";
    private const string Types = "Types.ck";
    private const string Prelude = "Prelude.ck";
    private const string Operators = "Operators.ck";
    private const string Assertions = "Assertions.ck";
    private const string Crash = "Crash.ck";
    private const string Terminal = "Terminal.ck";
    private const string StdioConsole = "StdioConsole.ck";

    /// <summary>The place of Operators.ck among <see cref="Units"/>, parsed first and with the structural glyphs alone.</summary>
    private const int OperatorsUnit = 3;

    private Stdlib(SourceTree tree, LexerRules rules, OperatorTable operators, IReadOnlyList<SourceFile> units)
    {
        Tree = tree;
        Rules = rules;
        OperatorTable = operators;
        Units = units;
        TypesUnit = units[1];
    }

    /// <summary>The source tree the units were read from.</summary>
    public SourceTree Tree { get; }

    /// <summary>
    /// The units in the order Floor.ckh, Types.ck, Prelude.ck, Operators.ck, Assertions.ck, Crash.ck, Terminal.ck,
    /// StdioConsole.ck.
    /// </summary>
    public IReadOnlyList<SourceFile> Units { get; }

    /// <summary>Types.ck, which declares the types every program needs, such as `Int`.</summary>
    public SourceFile TypesUnit { get; }

    /// <summary>How a program lexes: the structural glyphs and every glyph Operators.ck declares.</summary>
    public LexerRules Rules { get; }

    /// <summary>How a program's operators parse: the precedences Operators.ck declares.</summary>
    public OperatorTable OperatorTable { get; }

    /// <summary>
    /// Reads the units from <paramref name="directory"/> into the map of <paramref name="sink"/>. Null when it is no
    /// directory or a unit is refused, reported into <paramref name="sink"/>. The whole read and parse is one phase of <paramref name="clock"/>.
    /// </summary>
    public static Stdlib? Load(string directory, ErrorSink sink, PhaseClock clock) =>
        clock.Measure(PhaseNames.Stdlib, () => Boundary.Run(sink, () => LoadDirectory(directory, sink)));

    private static Stdlib? LoadDirectory(string directory, ErrorSink sink)
    {
        var tree = SourceTree.Disk(directory, sink.Map);
        if (tree is null)
        {
            return Missing(sink, $"the stdlib {directory} is not a directory");
        }

        return Load(tree, sink);
    }

    /// <summary>
    /// Reads the units from <paramref name="tree"/>, each file in the order of <see cref="Units"/>, so a refusal in an
    /// earlier unit sorts first. Null when a unit is missing, or the lexer, the parser or the operator table refuses
    /// one, reported into <paramref name="sink"/>.
    /// </summary>
    public static Stdlib? Load(SourceTree tree, ErrorSink sink) => Boundary.Run(sink, () =>
    {
        var units = new[] { Floor, Types, Prelude, Operators, Assertions, Crash, Terminal, StdioConsole };
        if (units.FirstOrDefault(unit => !tree.Holds(unit)) is { } missing)
        {
            return Missing(sink, $"the stdlib {tree.Root} has no {missing}");
        }

        IReadOnlyList<SourceText> files = [.. units.Select(unit => tree.Read(unit)!)];
        var operators = SourceParser.Parse(files[OperatorsUnit], LexerRules.Structural, OperatorTable.None, sink);
        if (OperatorTable.Of(operators.Items.OfType<OperatorDecl>(), sink) is not { } table)
        {
            return null;
        }

        var rules = LexerRules.WithOperators(operators.Items.OfType<OperatorDecl>().Select(declaration => declaration.Glyph));
        var parsed = new List<SourceFile>();
        foreach (var (file, index) in files.Select((file, index) => (file, index)))
        {
            if (index == OperatorsUnit)
            {
                parsed.Add(operators);
                continue;
            }

            parsed.Add(SourceParser.Parse(file, rules, table, sink));
        }

        return new Stdlib(tree, rules, table, parsed);
    });

    /// <summary>Reports <paramref name="message"/>, an error with no place in a source file, and answers no stdlib.</summary>
    private static Stdlib? Missing(ErrorSink sink, string message)
    {
        sink.Report(message);
        return null;
    }

    /// <summary>A program file, or null when it is refused into <paramref name="sink"/>.</summary>
    public SourceFile? Parse(SourceText file, ErrorSink sink) => Boundary.Run(sink, () => SourceParser.Parse(file, Rules, OperatorTable, sink));

    /// <summary>A config file, or null when it is refused into <paramref name="sink"/>.</summary>
    public ConfigFile? ParseConfig(SourceText file, ErrorSink sink) => Boundary.Run(sink, () => SourceParser.ParseConfig(file, Rules, OperatorTable, sink));
}
