using System.Net;
using System.Text;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Book;

/// <summary>
/// CkLang as HTML, each token in a span of its class. The compiler's own lexer reads the code, so the site colours what
/// ckc reads: a keyword is a word of <see cref="Syntax.Keywords"/>, a type a name that starts with a capital.
/// </summary>
public static class Highlighter
{
    public static string Html(string code)
    {
        var map = new SourceMap();
        var source = map.Add("block.ck", code);
        IReadOnlyList<Token> tokens;
        try
        {
            tokens = CoreLexer.Lex(source, LexerRules.Structural, new ErrorSink(map));
        }
        catch (ReportedRefusal)
        {
            // A block the lexer refuses, as a region cut inside a string, is shown as it stands, uncoloured.
            return WebUtility.HtmlEncode(code);
        }

        var html = new StringBuilder();
        foreach (var token in tokens)
        {
            AppendTrivia(html, token.LeadingTrivia);
            Append(html, Class(token), token.Text);
        }

        return html.ToString();
    }

    private static string? Class(Token token)
    {
        switch (token.Kind)
        {
            case TokenKind.Identifier when Syntax.Keywords.Contains(token.Text):
            case TokenKind.DeriveAll:
                return "kw";
            case TokenKind.Identifier when char.IsAsciiLetterUpper(token.Text[0]):
                return "ty";
            case TokenKind.Integer or TokenKind.Fraction:
                return "num";
            case TokenKind.String or TokenKind.Char:
                return "str";
            default:
                return null;
        }
    }

    /// <summary>Whitespace and line comments, the only trivia the lexer keeps; each comment runs to its line's end.</summary>
    private static void AppendTrivia(StringBuilder html, string trivia)
    {
        var at = 0;
        while (at < trivia.Length)
        {
            var comment = trivia.IndexOf(Syntax.LineComment, at, StringComparison.Ordinal);
            if (comment < 0)
            {
                Append(html, null, trivia[at..]);
                return;
            }

            var end = trivia.IndexOf(Syntax.NewLine, comment);
            if (end < 0)
            {
                end = trivia.Length;
            }

            Append(html, null, trivia[at..comment]);
            Append(html, "com", trivia[comment..end]);
            at = end;
        }
    }

    private static void Append(StringBuilder html, string? kind, string text)
    {
        if (text.Length == 0)
        {
            return;
        }

        var encoded = WebUtility.HtmlEncode(text);
        if (kind is null)
        {
            html.Append(encoded);
            return;
        }

        html.Append($"<span class=\"{kind}\">{encoded}</span>");
    }
}
