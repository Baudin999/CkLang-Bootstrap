using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The stdlib units a program needs, read from the stdlib's source tree by the one parser: Floor.ckh for the machine
/// leaves and the Floor functions, Types.ck for the aliases and the names of String and List, Prelude.ck for the
/// operator traits and their impls, and Operators.ck for the operators. Operators.ck is read first, with the
/// structural glyphs alone: the operators it declares decide how every other unit and every program lexes and parses.
/// </summary>
public sealed class Stdlib
{
    private const string Floor = "Floor.ckh";
    private const string Types = "Types.ck";
    private const string Prelude = "Prelude.ck";
    private const string Operators = "Operators.ck";

    private Stdlib(SourceTree tree)
    {
        Tree = tree;
        var operators = Read(tree, Operators, LexerRules.Structural, OperatorTable.None);
        var declarations = operators.Kinds.Operators;
        Rules = LexerRules.WithOperators(declarations.Select(declaration => declaration.Glyph));
        OperatorTable = OperatorTable.Of(declarations);
        var floor = Read(tree, Floor, Rules, OperatorTable);
        TypesUnit = Read(tree, Types, Rules, OperatorTable);
        Units = [floor, TypesUnit, Read(tree, Prelude, Rules, OperatorTable), operators];
        Hir = HirBuilder.Build(Units, OperatorTable);
    }

    /// <summary>The source tree the units were read from.</summary>
    public SourceTree Tree { get; }

    /// <summary>The units in the order Floor.ckh, Types.ck, Prelude.ck, Operators.ck.</summary>
    public IReadOnlyList<SourceFile> Units { get; }

    /// <summary>The HIR of <see cref="Units"/>, in their order.</summary>
    public HirProgram Hir { get; }

    /// <summary>Types.ck, which declares the types every program needs, such as `Int`.</summary>
    public SourceFile TypesUnit { get; }

    /// <summary>How a program lexes: the structural glyphs and every glyph Operators.ck declares.</summary>
    public LexerRules Rules { get; }

    /// <summary>How a program's operators parse: the precedences Operators.ck declares.</summary>
    public OperatorTable OperatorTable { get; }

    /// <summary>Reads the units from <paramref name="directory"/>. Throws at the first error.</summary>
    public static Stdlib Load(string directory) =>
        Load(SourceTree.Disk(directory) ?? throw new CompilerException($"the stdlib {directory} is not a directory"));

    /// <summary>Reads the units from <paramref name="tree"/>. Throws at the first error.</summary>
    public static Stdlib Load(SourceTree tree) => new(tree);

    public SourceFile Parse(SourceText file) => SourceParser.Parse(file, Rules, OperatorTable);

    public ConfigFile ParseConfig(SourceText file) => SourceParser.ParseConfig(file, Rules, OperatorTable);

    private static SourceFile Read(SourceTree tree, string unit, LexerRules rules, OperatorTable operators) =>
        SourceParser.Parse(tree.Read(unit) ?? throw new CompilerException($"the stdlib {tree.Root} has no {unit}"), rules, operators);
}
