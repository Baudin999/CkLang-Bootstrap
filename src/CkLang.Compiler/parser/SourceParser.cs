using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The recursive-descent parser of every file: its module header and its items, or a config file's bindings. It
/// consumes every token, trivia included, so the tree it builds prints back as the exact file it came from. It stops
/// at the first error, which it reports into the sink.
/// </summary>
public sealed class SourceParser
{
    private readonly TokenCursor _cursor;
    private readonly DeclarationParser _declarations;

    private SourceParser(TokenCursor cursor, OperatorTable operators)
    {
        _cursor = cursor;
        var paths = new PathReader(cursor);
        var types = new TypeParser(cursor, paths);
        _declarations = new DeclarationParser(cursor, types, new ExpressionParser(cursor, types, paths, operators));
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
        var cursor = new TokenCursor(file, CoreLexer.Lex(file, LexerRules.Structural, sink), sink);
        cursor.ExpectWord(Mod);
        return cursor.ExpectName(Expectations.ModuleName).Text;
    }

    /// <summary>A config file, `config { File &lt;- FileSystem }`, which has no module header. A refusal stops it as above.</summary>
    public static ConfigFile ParseConfig(SourceText file, LexerRules rules, OperatorTable operators, ErrorSink sink) =>
        new SourceParser(new TokenCursor(file, CoreLexer.Lex(file, rules, sink), sink), operators).ParseConfigFile();

    private SourceFile ParseFile()
    {
        var mod = _cursor.ExpectWord(Mod);
        var name = _cursor.ExpectName(Expectations.ModuleName);
        var provides = _cursor.Current.Is(Provides) ? _cursor.Take() : null;
        var module = new ModuleDecl(File, mod, name, provides, provides is null ? null : _cursor.ExpectName(Expectations.EffectName));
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
        var bindings = new List<ConfigBinding>();
        while (!_cursor.Current.Is(CloseBrace))
        {
            bindings.Add(new ConfigBinding(File, _cursor.ExpectName(Expectations.EffectName), _cursor.Expect(Answers),
                _cursor.ExpectName(Expectations.ModuleName)));
        }

        var close = _cursor.Take();
        return new ConfigFile(File, keyword, open, bindings, close,
            _cursor.Current.Kind == TokenKind.EndOfFile ? _cursor.Current : throw _cursor.Unexpected(Expectations.EndOfFile));
    }
}
