using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// Reads a stdlib unit for the declarations the compiler needs: the machine leaves and the Floor functions, the
/// aliases, the newtypes by name and traits, the traits, the impls and the operators. It skims the unit, so a
/// glyph or a form this compiler does not parse yet is stepped over, never read.
/// </summary>
public sealed class StdlibReader
{
    private readonly TokenCursor _cursor;
    private readonly IReadOnlyDictionary<string, Func<StdlibItem?>> _readers;

    private StdlibReader(TokenCursor cursor)
    {
        _cursor = cursor;
        var types = new TypeParser(cursor);
        var declarations = new DeclarationReader(cursor, types);
        _readers = new Dictionary<string, Func<StdlibItem?>>(StringComparer.Ordinal)
        {
            [Fn] = declarations.ReadFn,
            [TypeWord] = declarations.ReadAlias,
            [Newtype] = declarations.ReadNewtype,
            [Trait] = declarations.ReadTrait,
            [Impl] = new ImplReader(cursor, types).Read,
            [Operator] = new OperatorReader(cursor).Read,
        };
    }

    public static StdlibUnit Read(SourceText file) =>
        new StdlibReader(new TokenCursor(file, CoreLexer.Lex(file, LexerRules.Skim))).ReadUnit();

    private StdlibUnit ReadUnit()
    {
        _cursor.ExpectWord(Mod);
        var module = _cursor.ExpectName(Expectations.ModuleName);
        var items = new List<StdlibItem>();
        while (_cursor.Current.Kind != TokenKind.EndOfFile)
        {
            if (ReadItem() is { } item)
            {
                items.Add(item);
            }
        }

        return new StdlibUnit(_cursor.File, module, items);
    }

    private StdlibItem? ReadItem()
    {
        if (_cursor.Current.Kind == TokenKind.Identifier && _readers.TryGetValue(_cursor.Current.Text, out var read))
        {
            return read();
        }

        Skimmer.SkipItem(_cursor);
        return null;
    }
}
