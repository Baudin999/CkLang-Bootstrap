using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Lexer;

/// <summary>
/// One token and the trivia in front of it. Whitespace and comments ride as leading trivia, and the end-of-file token
/// carries whatever trails the last real token, so concatenating every token's <see cref="ToString"/> rebuilds the file
/// byte for byte.
/// </summary>
public sealed class Token(TokenKind kind, string leadingTrivia, int leadingStart, string text, TextSpan span, string? decoded = null, uint? scalar = null)
{
    public TokenKind Kind { get; } = kind;

    public string LeadingTrivia { get; } = leadingTrivia;

    public string Text { get; } = text;

    /// <summary>The token's own text, without trivia.</summary>
    public TextSpan Span { get; } = span;

    /// <summary>The token with its leading trivia.</summary>
    public TextSpan FullSpan { get; } = new(leadingStart, span.End);

    /// <summary>The text a string or a char literal stands for, once the lexer read its escapes; null for any other token.</summary>
    public string? Decoded { get; } = decoded;

    /// <summary>The Unicode scalar value a char literal writes; null for any other token.</summary>
    public uint? Scalar { get; } = scalar;

    public bool Is(string text) => Kind != TokenKind.String && Text == text;

    /// <summary>
    /// The token read as its first <paramref name="length"/> characters, which keep its leading trivia, and the
    /// glyph that follows them, as a type's closing `&gt;` reads a `&gt;&gt;`.
    /// </summary>
    public (Token First, Token After) Split(int length)
    {
        var at = Span.Start + length;
        return (new(Kind, LeadingTrivia, FullSpan.Start, Text[..length], new(Span.Start, at)),
            new(Kind, string.Empty, at, Text[length..], new(at, Span.End)));
    }

    public override string ToString() => LeadingTrivia + Text;
}
