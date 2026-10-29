using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The stdlib units a program needs, read from the stdlib's source tree by the one parser: Floor.ckh for the machine
/// leaves and the Floor functions, Types.ck for the aliases and the names of String and List, Prelude.ck for the
/// operator traits and their impls, and Operators.ck for the operators. Operators.ck is parsed first, with the
/// structural glyphs alone: the operators it declares decide how every other unit and every program lexes and parses.
/// One Stdlib serves many compiles, so it holds the parse alone: each compile builds the HIR of these units itself.
/// </summary>
public sealed class Stdlib
{
    private const string Floor = "Floor.ckh";
    private const string Types = "Types.ck";
    private const string Prelude = "Prelude.ck";
    private const string Operators = "Operators.ck";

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

    /// <summary>The units in the order Floor.ckh, Types.ck, Prelude.ck, Operators.ck.</summary>
    public IReadOnlyList<SourceFile> Units { get; }

    /// <summary>Types.ck, which declares the types every program needs, such as `Int`.</summary>
    public SourceFile TypesUnit { get; }

    /// <summary>How a program lexes: the structural glyphs and every glyph Operators.ck declares.</summary>
    public LexerRules Rules { get; }

    /// <summary>How a program's operators parse: the precedences Operators.ck declares.</summary>
    public OperatorTable OperatorTable { get; }

    /// <summary>Reads the units from <paramref name="directory"/> into the map of <paramref name="sink"/>. Null when one is refused.</summary>
    public static Stdlib? Load(string directory, ErrorSink sink) =>
        Load(SourceTree.Disk(directory, sink.Map) ?? throw new CompilerException($"the stdlib {directory} is not a directory"), sink);

    /// <summary>
    /// Reads the units from <paramref name="tree"/>, each file in the order of <see cref="Units"/>, so a refusal in an
    /// earlier unit sorts first. Null when the lexer, the parser or the operator table refuses one, its refusal reported
    /// into <paramref name="sink"/>.
    /// </summary>
    public static Stdlib? Load(SourceTree tree, ErrorSink sink)
    {
        IReadOnlyList<SourceText> files = [.. new[] { Floor, Types, Prelude, Operators }
            .Select(unit => tree.Read(unit) ?? throw new CompilerException($"the stdlib {tree.Root} has no {unit}"))];
        return Boundary.Run(sink, () =>
        {
            var operators = SourceParser.Parse(files[3], LexerRules.Structural, OperatorTable.None, sink);
            if (OperatorTable.Of(operators.Items.OfType<OperatorDecl>(), sink) is not { } table)
            {
                return null;
            }

            var rules = LexerRules.WithOperators(operators.Items.OfType<OperatorDecl>().Select(declaration => declaration.Glyph));
            return new Stdlib(tree, rules, table, [.. files.Take(3).Select(file => SourceParser.Parse(file, rules, table, sink)), operators]);
        });
    }

    /// <summary>A program file, or null when it is refused into <paramref name="sink"/>.</summary>
    public SourceFile? Parse(SourceText file, ErrorSink sink) => Boundary.Run(sink, () => SourceParser.Parse(file, Rules, OperatorTable, sink));

    /// <summary>A config file, or null when it is refused into <paramref name="sink"/>.</summary>
    public ConfigFile? ParseConfig(SourceText file, ErrorSink sink) => Boundary.Run(sink, () => SourceParser.ParseConfig(file, Rules, OperatorTable, sink));
}
