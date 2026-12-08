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
        var types = new TypeParser(cursor, paths, operators);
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
    public static string ModuleName(SourceText file, ErrorSink sink) =>
        Header(new TokenCursor(file, CoreLexer.LexFirst(file, LexerRules.Structural, sink, HeaderTokens), sink)).Name.Text;

    /// <summary>
    /// A config file, `config { File &lt;- FileSystem }`, which has no module header, and may list the actors the
    /// Supervisor starts, `actors: [ Ping {}, Pong {} ]`. A refusal stops it as above.
    /// </summary>
    public static ConfigFile ParseConfig(SourceText file, LexerRules rules, OperatorTable operators, ErrorSink sink) =>
        new SourceParser(new TokenCursor(file, CoreLexer.Lex(file, rules, sink), sink), operators).ParseConfigFile();

    /// <summary>The module header, `mod Name` and then `provides Effect` for a provider: at most this many tokens.</summary>
    private const int HeaderTokens = 4;

    private static ModuleDecl Header(TokenCursor cursor)
    {
        var mod = cursor.ExpectWord(Mod);
        var name = cursor.ExpectName(Expectations.ModuleName);
        var provides = cursor.Current.Is(Provides) ? cursor.Take() : null;
        return new ModuleDecl(cursor.File, mod, name, provides, provides is null ? null : cursor.ExpectName(Expectations.EffectName));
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
        var members = new List<Node>();
        while (!_cursor.Current.Is(CloseBrace))
        {
            members.Add(ParseConfigMember(members));
        }

        var close = _cursor.Take();
        return new ConfigFile(File, keyword, open, members, close,
            _cursor.Current.Kind == TokenKind.EndOfFile ? _cursor.Current : throw _cursor.Unexpected(Expectations.EndOfFile));
    }

    /// <summary>A binding, `File &lt;- FileSystem`, or the one actor list, `actors: [ Ping {}, … ]`, after the <paramref name="read"/> members.</summary>
    private Node ParseConfigMember(IReadOnlyList<Node> read)
    {
        if (!(_cursor.Current.Is(ActorsWord) && _cursor.Peek(1).Is(Colon)))
        {
            return new ConfigBinding(File, _cursor.ExpectName(Expectations.ConfigMember), _cursor.Expect(Answers),
                _cursor.ExpectName(Expectations.ModuleName));
        }

        if (read.OfType<ConfigActors>().Any())
        {
            throw _cursor.Refuse(_cursor.Current.Span, "a config file lists its actors once",
                "Write every actor the Supervisor starts in the one `actors: [ … ]`.", ErrorCodes.ActorsListedTwice);
        }

        return new ConfigActors(File, _cursor.Take(), _cursor.Take(), _cursor.Expect(OpenBracket),
            _cursor.Separated(ParseConfigActor, CloseBracket, trailing: true), _cursor.Expect(CloseBracket));
    }

    /// <summary>`Ping {}`: an actor's type and its braces, which hold no field yet.</summary>
    private ConfigActor ParseConfigActor() =>
        new(File, _cursor.ExpectName(Expectations.ActorType), _cursor.Expect(OpenBrace), _cursor.Expect(CloseBrace), _cursor.TakeIf(Comma));
}
