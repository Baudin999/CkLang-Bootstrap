using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>The parser's position in one file's tokens: it looks, takes, and names what it expected but did not find.</summary>
public sealed class TokenCursor(SourceText file, IReadOnlyList<Token> tokens)
{
    private const string PlacementHelp = "The parser stops at the first token it cannot place.";

    private int _at;

    public SourceText File { get; } = file;

    public Token Current => tokens[_at];

    /// <summary>The token <paramref name="ahead"/> places after the current one, or the end of file.</summary>
    public Token Peek(int ahead) => tokens[Math.Min(_at + ahead, tokens.Count - 1)];

    public static bool IsName(Token token) => token.Kind == TokenKind.Identifier && !Keywords.Contains(token.Text);

    public Token Take() => tokens[_at++];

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

    public DiagnosticException Unexpected(string expected) =>
        new(File, Current.Span,
            $"expected {expected}, found {(Current.Kind == TokenKind.EndOfFile ? Expectations.EndOfFile : $"`{Current.Text}`")}",
            PlacementHelp);
}
