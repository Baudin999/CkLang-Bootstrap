using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The stdlib units a program needs, read from the stdlib directory: Floor.ckh for the machine leaves and the Floor
/// functions, Types.ck for the aliases and the names of String and List, Prelude.ck for the operator traits and their
/// impls, and Operators.ck for the operators. The operators come first in use: they decide how a program lexes and
/// parses, so the driver reads them before any program file, and the checker gives the rest their meaning.
/// </summary>
public sealed class Stdlib
{
    private const string Floor = "Floor.ckh";
    private const string Types = "Types.ck";
    private const string Prelude = "Prelude.ck";
    private const string Operators = "Operators.ck";

    private Stdlib(IReadOnlyList<StdlibUnit> units)
    {
        Units = units;
        var operators = units.SelectMany(unit => unit.All<OperatorDecl>()).ToList();
        Rules = LexerRules.WithOperators(operators.Select(declaration => declaration.Glyph));
        OperatorTable = OperatorTable.Of(operators);
    }

    public IReadOnlyList<StdlibUnit> Units { get; }

    /// <summary>How a program lexes: the structural glyphs and every glyph Operators.ck declares.</summary>
    public LexerRules Rules { get; }

    /// <summary>How a program's operators parse: the precedences Operators.ck declares.</summary>
    public OperatorTable OperatorTable { get; }

    /// <summary>Reads the units from <paramref name="directory"/>. Throws at the first error.</summary>
    public static Stdlib Load(string directory)
    {
        if (!Directory.Exists(directory))
        {
            throw new CompilerException($"the stdlib {directory} is not a directory");
        }

        return new Stdlib([.. new[] { Floor, Types, Prelude, Operators }.Select(unit => Read(directory, unit))]);
    }

    public SourceFile Parse(string path) => SourceParser.Parse(SourceText.Load(path), Rules, OperatorTable);

    private static StdlibUnit Read(string directory, string unit)
    {
        var path = Path.Combine(directory, unit);
        return File.Exists(path)
            ? StdlibReader.Read(SourceText.Load(path))
            : throw new CompilerException($"the stdlib {directory} has no {unit}");
    }
}
