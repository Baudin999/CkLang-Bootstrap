using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>The parser's position in one file's tokens: it looks, takes, and names what it expected but did not find.</summary>
public sealed class TokenCursor(SourceText file, IReadOnlyList<Token> tokens)
{
    private const string PlacementHelp = "The parser stops at the first token it cannot place.";

    private int _at;

    public SourceText File { get; } = file;

    public Token Current => tokens[_at];

    /// <summary>The position, to return to with <see cref="Reset"/> when a tentative read fails.</summary>
    public int Mark => _at;

    public void Reset(int mark) => _at = mark;

    /// <summary>The token <paramref name="ahead"/> places after the current one, or the end of file.</summary>
    public Token Peek(int ahead) => tokens[Math.Min(_at + ahead, tokens.Count - 1)];

    public static bool IsName(Token token) => token.Kind == TokenKind.Identifier && !Keywords.Contains(token.Text);

    public Token Take() => tokens[_at++];

    public Token? TakeIf(string glyph) => Current.Kind == TokenKind.Punctuation && Current.Text == glyph ? Take() : null;

    public Token Expect(string glyph) => TakeIf(glyph) ?? throw Unexpected($"`{glyph}`");

    public Token ExpectWord(string word) =>
        Current.Kind == TokenKind.Identifier && Current.Text == word ? Take() : throw Unexpected($"`{word}`");

    public Token ExpectName(string what) => IsName(Current) ? Take() : throw Unexpected(what);

    public DiagnosticException Unexpected(string expected) =>
        new(File, Current.Span, null,
            $"expected {expected}, found {(Current.Kind == TokenKind.EndOfFile ? Expectations.EndOfFile : $"`{Current.Text}`")}",
            PlacementHelp);
}
