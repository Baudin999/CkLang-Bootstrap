using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Lexer;

/// <summary>
/// One token and the trivia in front of it. Whitespace and comments ride as leading trivia, and the end-of-file token
/// carries whatever trails the last real token, so concatenating every token's <see cref="ToString"/> rebuilds the file
/// byte for byte.
/// </summary>
public sealed class Token(TokenKind kind, string leadingTrivia, int leadingStart, string text, TextSpan span)
{
    public TokenKind Kind { get; } = kind;

    public string LeadingTrivia { get; } = leadingTrivia;

    public string Text { get; } = text;

    /// <summary>The token's own text, without trivia.</summary>
    public TextSpan Span { get; } = span;

    /// <summary>The token with its leading trivia.</summary>
    public TextSpan FullSpan { get; } = new(leadingStart, span.End);

    public bool Is(string text) => Kind != TokenKind.String && Text == text;

    public override string ToString() => LeadingTrivia + Text;
}
