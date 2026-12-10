using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The recursive-descent parser of every file: its module header and its items, or a config file's value. It
/// consumes every token, trivia included, so the tree it builds prints back as the exact file it came from. It stops
/// at the first error, which it reports into the sink.
/// </summary>
public sealed class SourceParser
{
    private readonly TokenCursor _cursor;
    private readonly DeclarationParser _declarations;
    private readonly ExpressionParser _expressions;

    private SourceParser(TokenCursor cursor, OperatorTable operators)
    {
        _cursor = cursor;
        var paths = new PathReader(cursor);
        var types = new TypeParser(cursor, paths, operators);
        _expressions = new ExpressionParser(cursor, types, paths, operators);
        _declarations = new DeclarationParser(cursor, types, paths, _expressions);
    }

    private SourceText File => _cursor.File;

    /// <summary>
    /// A program file or a stdlib unit: the same grammar reads both. A refusal of the lexer or the parser is reported
    /// into <paramref name="sink"/> and stops the parse with a <see cref="ReportedRefusal"/>, which the driver catches.
    /// </summary>
    public static SourceFile Parse(SourceText file, LexerRules rules, OperatorTable operators, ErrorSink sink) =>
        new SourceParser(new TokenCursor(file, CoreLexer.Lex(file, rules, sink), sink), operators).ParseFile();

    /// <summary>
    /// The name of the module <paramref name="file"/> declares, read from its header alone with the structural glyphs, so
    /// before the operators of the stdlib are known. A malformed header is refused as <see cref="Parse"/> refuses it.
    /// </summary>
    public static string ModuleName(SourceText file, ErrorSink sink)
    {
        var cursor = new TokenCursor(file, CoreLexer.LexFirst(file, LexerRules.Structural, sink, NameTokens), sink);
        cursor.ExpectWord(Mod);
        return cursor.ExpectName(Expectations.ModuleName).Text;
    }

    /// <summary>
    /// A config file, `config { effects: [ … ], actors: [ … ] }`, which has no module header: the fields of its one value,
    /// each read as a record literal's field is. A refusal stops it as above.
    /// </summary>
    public static ConfigFile ParseConfig(SourceText file, LexerRules rules, OperatorTable operators, ErrorSink sink) =>
        new SourceParser(new TokenCursor(file, CoreLexer.Lex(file, rules, sink), sink), operators).ParseConfigFile();

    /// <summary>The tokens of the module header that name the module, `mod Name`.</summary>
    private const int NameTokens = 2;

    /// <summary>`mod Name`, and then `provides Effect` for a provider, or `provides File, Directory` for one of several effects.</summary>
    private static ModuleDecl Header(TokenCursor cursor)
    {
        var mod = cursor.ExpectWord(Mod);
        var name = cursor.ExpectName(Expectations.ModuleName);
        if (!cursor.Current.Is(Provides))
        {
            return new ModuleDecl(cursor.File, mod, name, null, []);
        }

        var provides = cursor.Take();
        var effects = cursor.Separated(() => new ProvidedEffect(cursor.File, cursor.ExpectName(Expectations.EffectName), cursor.TakeIf(Comma)));
        return new ModuleDecl(cursor.File, mod, name, provides, effects);
    }

    private SourceFile ParseFile()
    {
        var module = Header(_cursor);
        var items = new List<Item>();
        while (_cursor.Current.Kind != TokenKind.EndOfFile)
        {
            items.Add(_declarations.Parse());
        }

        return new SourceFile(File, module, items, _cursor.Current);
    }

    private ConfigFile ParseConfigFile()
    {
        var keyword = _cursor.ExpectWord(ConfigWord);
        var open = _cursor.Expect(OpenBrace);
        var fields = _expressions.Fields();
        var close = _cursor.Expect(CloseBrace);
        if (_cursor.Current.Kind != TokenKind.EndOfFile)
        {
            throw _cursor.Unexpected(Expectations.EndOfFile);
        }

        return new ConfigFile(File, keyword, open, fields, close, _cursor.Current);
    }
}
