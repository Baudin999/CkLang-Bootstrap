using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Lexer;

/// <summary>
/// The words of a source file as the core lexer reads them, each with the class a reader colours it by: a keyword is a
/// word of <see cref="Syntax.Keywords"/>, a type a name that starts with a capital, and a comment a line comment of the
/// trivia. It runs the lexer alone, over the structural glyphs, so it needs no stdlib and is fast enough to run on
/// every edit. The book and the IDE colour CkLang by it, so both colour what ckc reads.
/// </summary>
public static class Highlights
{
    /// <summary>
    /// Every stretch of <paramref name="source"/> that has a class, in source order. A refusal of the lexer, reported
    /// into <paramref name="sink"/>, stops it with a <see cref="ReportedRefusal"/>, which the driver's boundary answers.
    /// </summary>
    public static IReadOnlyList<Highlight> Of(SourceText source, ErrorSink sink)
    {
        var tokens = CoreLexer.Lex(source, LexerRules.Structural, sink);
        var highlights = new List<Highlight>();
        foreach (var token in tokens)
        {
            Comments(highlights, token.LeadingTrivia, token.FullSpan.Start);
            if (Class(token) is { } kind)
            {
                highlights.Add(new Highlight(token.Span, kind));
            }
        }

        return highlights;
    }

    private static HighlightClass? Class(Token token)
    {
        switch (token.Kind)
        {
            case TokenKind.Identifier when Syntax.Keywords.Contains(token.Text):
            case TokenKind.DeriveAll:
                return HighlightClass.Keyword;
            case TokenKind.Identifier when char.IsAsciiLetterUpper(token.Text[0]):
                return HighlightClass.Type;
            case TokenKind.Integer or TokenKind.Fraction:
                return HighlightClass.Number;
            case TokenKind.String or TokenKind.Char:
                return HighlightClass.Text;
            default:
                return null;
        }
    }

    /// <summary>
    /// Each line comment of <paramref name="trivia"/>, which starts at <paramref name="start"/> of its file. Whitespace
    /// and line comments are the only trivia the lexer keeps, and each comment runs to its line's end.
    /// </summary>
    private static void Comments(List<Highlight> highlights, string trivia, int start)
    {
        var at = trivia.IndexOf(Syntax.LineComment, StringComparison.Ordinal);
        while (at >= 0)
        {
            var end = trivia.IndexOf(Syntax.NewLine, at);
            if (end < 0)
            {
                end = trivia.Length;
            }

            highlights.Add(new Highlight(new TextSpan(start + at, start + end), HighlightClass.Comment));
            at = trivia.IndexOf(Syntax.LineComment, end, StringComparison.Ordinal);
        }
    }
}
