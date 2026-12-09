using System.Net;
using Markdig.Renderers;
using Markdig.Renderers.Html;
using Markdig.Syntax;

namespace CkLang.Book;

/// <summary>
/// Renders a fenced block by the kind book/README.md gives it. A `ck` block is CkLang, coloured, and captioned with the
/// listing file it shows. An `output` block is captioned with the ckc command that printed it. An `sh` or `text` block
/// is shown as it stands.
/// </summary>
public sealed class FenceRenderer : HtmlObjectRenderer<CodeBlock>
{
    private const string CkKind = "ck";
    private const string OutputKind = "output";

    protected override void Write(HtmlRenderer renderer, CodeBlock obj)
    {
        var kind = string.Empty;
        var arguments = string.Empty;
        if (obj is FencedCodeBlock fence)
        {
            kind = fence.Info ?? string.Empty;
            arguments = fence.Arguments ?? string.Empty;
        }

        var code = obj.Lines.ToString();
        var body = WebUtility.HtmlEncode(code);
        if (kind == CkKind)
        {
            body = Highlighter.Html(code);
        }

        renderer.Write($"<figure class=\"fence {WebUtility.HtmlEncode(kind)}\">");
        var caption = Caption(kind, arguments);
        if (caption.Length > 0)
        {
            renderer.Write($"<figcaption>{WebUtility.HtmlEncode(caption)}</figcaption>");
        }

        renderer.Write($"<pre><code>{body}</code></pre></figure>\n");
    }

    /// <summary>
    /// What the block's arguments name for a reader. A `ck` block names `chapter/listing/file#region`, shown as
    /// `listing/file`. An `output` block names `chapter/target verb args...`, shown as the command `ckc verb target args`.
    /// </summary>
    private static string Caption(string kind, string arguments)
    {
        var words = arguments.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (words.Length == 0)
        {
            return string.Empty;
        }

        var target = words[0];
        var slash = target.IndexOf('/', StringComparison.Ordinal);
        if (slash >= 0)
        {
            target = target[(slash + 1)..];
        }

        if (kind == CkKind)
        {
            var region = target.IndexOf('#', StringComparison.Ordinal);
            if (region >= 0)
            {
                target = target[..region];
            }

            return target;
        }

        if (kind == OutputKind && words.Length > 1)
        {
            return string.Join(' ', ["ckc", words[1], target, .. words[2..]]);
        }

        return string.Empty;
    }
}
