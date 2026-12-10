using System.Net;
using System.Text;
using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Book;

/// <summary>
/// CkLang as HTML, each stretch <see cref="Highlights"/> classes in a span of its class, so the site colours what ckc
/// reads, as the IDE does.
/// </summary>
public static class Highlighter
{
    public static string Html(string code)
    {
        var map = new SourceMap();
        var source = map.Add("block.ck", code);
        var sink = new ErrorSink(map);
        if (Boundary.Run(sink, () => Highlights.Of(source, sink)) is not { } highlights)
        {
            // A block the lexer refuses, as a region cut inside a string, is shown as it stands, uncoloured.
            return WebUtility.HtmlEncode(code);
        }

        var html = new StringBuilder();
        var at = 0;
        foreach (var highlight in highlights)
        {
            html.Append(WebUtility.HtmlEncode(code[at..highlight.Span.Start]));
            html.Append($"<span class=\"{Class(highlight.Class)}\">{WebUtility.HtmlEncode(source.Slice(highlight.Span))}</span>");
            at = highlight.Span.End;
        }

        html.Append(WebUtility.HtmlEncode(code[at..]));
        return html.ToString();
    }

    /// <summary>The class of the site's style sheet each highlight class is drawn by.</summary>
    private static string Class(HighlightClass kind)
    {
        switch (kind)
        {
            case HighlightClass.Keyword:
                return "kw";
            case HighlightClass.Type:
                return "ty";
            case HighlightClass.Number:
                return "num";
            case HighlightClass.Text:
                return "str";
            case HighlightClass.Comment:
                return "com";
            default:
                throw new InvalidOperationException($"the site draws no highlight class {kind}");
        }
    }
}
