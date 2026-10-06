using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The stdlib units a program needs, read from the stdlib directory by the one parser: Floor.ckh for the machine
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

    private Stdlib(string directory)
    {
        var operators = Read(directory, Operators, LexerRules.Structural, OperatorTable.None);
        var declarations = operators.Items.OfType<OperatorDecl>().ToList();
        Rules = LexerRules.WithOperators(declarations.Select(declaration => declaration.Glyph));
        OperatorTable = OperatorTable.Of(declarations);
        var floor = Read(directory, Floor, Rules, OperatorTable);
        TypesUnit = Read(directory, Types, Rules, OperatorTable);
        Units = [floor, TypesUnit, Read(directory, Prelude, Rules, OperatorTable), operators];
    }

    /// <summary>The units in the order Floor.ckh, Types.ck, Prelude.ck, Operators.ck.</summary>
    public IReadOnlyList<SourceFile> Units { get; }

    /// <summary>Types.ck, which declares the types every program needs, such as `Int`.</summary>
    public SourceFile TypesUnit { get; }

    /// <summary>How a program lexes: the structural glyphs and every glyph Operators.ck declares.</summary>
    public LexerRules Rules { get; }

    /// <summary>How a program's operators parse: the precedences Operators.ck declares.</summary>
    public OperatorTable OperatorTable { get; }

    /// <summary>Reads the units from <paramref name="directory"/>. Throws at the first error.</summary>
    public static Stdlib Load(string directory) =>
        Directory.Exists(directory) ? new Stdlib(directory) : throw new CompilerException($"the stdlib {directory} is not a directory");

    public SourceFile Parse(string path) => SourceParser.Parse(SourceText.Load(path), Rules, OperatorTable);

    public ConfigFile ParseConfig(string path) => SourceParser.ParseConfig(SourceText.Load(path), Rules, OperatorTable);

    private static SourceFile Read(string directory, string unit, LexerRules rules, OperatorTable operators)
    {
        var path = Path.Combine(directory, unit);
        return File.Exists(path)
            ? SourceParser.Parse(SourceText.Load(path), rules, operators)
            : throw new CompilerException($"the stdlib {directory} has no {unit}");
    }
}
