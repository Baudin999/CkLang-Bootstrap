using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The parser's position in one file's tokens: it looks, takes, and names what it expected but did not find. It reports
/// every refusal of the parser into the sink.
/// </summary>
public sealed class TokenCursor(SourceText file, IReadOnlyList<Token> lexed, ErrorSink sink)
{
    private const string PlacementHelp = "The parser stops at the first token it cannot place.";

    private readonly List<Token> _tokens = [.. lexed];

    private int _at;

    public SourceText File { get; } = file;

    public Token Current => _tokens[_at];

    /// <summary>The token <paramref name="ahead"/> places after the current one, or the end of file.</summary>
    public Token Peek(int ahead) => _tokens[Math.Min(_at + ahead, _tokens.Count - 1)];

    /// <summary>
    /// The token <paramref name="ahead"/> places after the current one, each glyph made only of `&gt;` read as
    /// one `&gt;` and the glyph after it, the way <see cref="ExpectClosing"/> reads them. It only peeks.
    /// </summary>
    public Token PeekClosing(int ahead)
    {
        var left = ahead;
        for (var at = _at; at < _tokens.Count; at++)
        {
            var token = _tokens[at];
            if (!Closes(token))
            {
                if (left == 0)
                {
                    return token;
                }

                left--;
                continue;
            }

            if (left < token.Text.Length)
            {
                return Closings(token).ElementAt(left);
            }

            left -= token.Text.Length;
        }

        return _tokens[^1];
    }

    /// <summary>
    /// The `&gt;` that closes a type's arguments. A glyph made only of it, as `&gt;&gt;` in `Option&lt;String&lt;5&gt;&gt;`,
    /// gives its first `&gt;` and leaves the rest as the current token.
    /// </summary>
    public Token ExpectClosing()
    {
        if (!Closes(Current))
        {
            return Expect(Greater);
        }

        var (first, rest) = Current.Split(Greater.Length);
        _tokens[_at] = rest;
        return first;
    }

    /// <summary>
    /// One past the <paramref name="close"/> that matches the <paramref name="open"/> <paramref name="ahead"/> places
    /// after the current token, or the end of file. It only peeks.
    /// </summary>
    public int Matching(int ahead, string open, string close)
    {
        var depth = 0;
        do
        {
            depth += Peek(ahead).Is(open) ? 1 : Peek(ahead).Is(close) ? -1 : 0;
            ahead++;
        }
        while (depth > 0 && Peek(ahead).Kind != TokenKind.EndOfFile);

        return ahead;
    }

    public static bool IsName(Token token) => token.Kind == TokenKind.Identifier && !Keywords.Contains(token.Text);

    public Token Take() => _tokens[_at++];

    public Token? TakeIf(string glyph) => Current.Kind == TokenKind.Punctuation && Current.Text == glyph ? Take() : null;

    public Token Expect(string glyph) => TakeIf(glyph) ?? throw Unexpected($"`{glyph}`");

    public Token ExpectWord(string word) =>
        Current.Kind == TokenKind.Identifier && Current.Text == word ? Take() : throw Unexpected($"`{word}`");

    public Token ExpectName(string what) => IsName(Current) ? Take() : throw Unexpected(what);

    /// <summary>Any word, a keyword included: the name of an attribute such as `trait:`.</summary>
    public Token ExpectAnyWord(string what) => Current.Kind == TokenKind.Identifier ? Take() : throw Unexpected(what);

    /// <summary>
    /// The one reader of a comma-separated list, whose items each hold the comma after them. Without
    /// <paramref name="close"/> the list has one item or more. With it the list may be empty, and with
    /// <paramref name="trailing"/> a comma may end it before <paramref name="close"/>.
    /// </summary>
    public List<T> Separated<T>(Func<T> read, string? close = null, bool trailing = false)
        where T : ISeparated
    {
        var items = new List<T>();
        while (items.Count == 0
            ? close is null || !Current.Is(close)
            : items[^1].Comma is not null && !(trailing && Current.Is(close!)))
        {
            items.Add(read());
        }

        return items;
    }

    /// <summary>
    /// The peeking twin of <see cref="Separated"/>: one past the <paramref name="close"/> of a list of one item or
    /// more that starts <paramref name="at"/> tokens ahead, where <paramref name="item"/> finds one past each item.
    /// Null when no such list starts there. It reads through <paramref name="peek"/>, so nothing moves.
    /// </summary>
    public static int? SeparatedEnd(Func<int, Token> peek, int at, Func<int, int?> item, string close)
    {
        var end = item(at);
        while (end is { } after && peek(after).Is(Comma))
        {
            end = item(after + 1);
        }

        return end is { } last && peek(last).Is(close) ? last + 1 : null;
    }

    /// <summary>
    /// Whether a type's closing `&gt;` splits this token: a longer glyph made only of `&gt;`, as `&gt;&gt;`. A `&gt;=` stays
    /// one token.
    /// </summary>
    private static bool Closes(Token token) =>
        token.Kind == TokenKind.Punctuation && token.Text.Length > Greater.Length && token.Text.All(c => c == Greater[0]);

    /// <summary>The token as a type's arguments read it: a glyph made only of `&gt;` is one `&gt;` and what follows.</summary>
    private static IEnumerable<Token> Closings(Token token)
    {
        if (!Closes(token))
        {
            return [token];
        }

        var (first, rest) = token.Split(Greater.Length);
        return [first, .. Closings(rest)];
    }

    /// <summary>Reports that the current token is not <paramref name="expected"/>, and answers the parser's stop.</summary>
    public ReportedRefusal Unexpected(string expected) =>
        Refuse(Current.Span,
            $"expected {expected}, found {(Current.Kind == TokenKind.EndOfFile ? Expectations.EndOfFile : $"`{Current.Text}`")}",
            PlacementHelp);

    /// <summary>Reports a refusal at <paramref name="span"/> of the file, and answers the parser's stop.</summary>
    public ReportedRefusal Refuse(TextSpan span, string message, string help, string? code = null) => sink.Refuse(File.Place(span), message, help, code);
}
