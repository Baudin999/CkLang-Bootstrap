using System.Net;
using System.Reflection;
using System.Text;
using Markdig;
using Markdig.Extensions.AutoIdentifiers;
using Markdig.Renderers;
using Markdig.Renderers.Html;
using Markdig.Syntax;
using Markdig.Syntax.Inlines;

namespace CkLang.Book;

/// <summary>The archive a reader downloads, a file the site serves beside its pages, and the commit it was built from.</summary>
public sealed record Download(string File, string Commit);

/// <summary>
/// The book as a static site: a front page with the contents, and one page per written chapter in the order SUMMARY.md
/// gives, each with the contents beside it and links to the chapters before and after. It reads the book and never
/// writes into it.
/// </summary>
public static class Site
{
    /// <summary>The chapter that installs ckc, as book/README.md names its file; the download links to it.</summary>
    private const string GettingStarted = "02-getting-started.md";
    private const string InstallAnchor = "#install-ckc";
    private const string Stylesheet = "style.css";
    private const string FrontPage = "index.html";

    /// <summary>How a page links the front page: its folder, so a server never has to strip `index.html` from a link.</summary>
    private const string FrontLink = "./";

    private static readonly MarkdownPipeline Pipeline = new MarkdownPipelineBuilder()
        .UsePipeTables()
        .UseAutoIdentifiers(AutoIdentifierOptions.GitHub)
        .UseAutoLinks()
        .Build();

    /// <summary>Writes the site of the book at <paramref name="book"/> into <paramref name="output"/>.</summary>
    public static void Render(string book, string output, Download? download)
    {
        var source = Path.Combine(book, "src");
        var summary = Summary.Read(Path.Combine(source, "SUMMARY.md"));
        var chapters = summary.Written();
        var title = Title(Path.Combine(book, "book.toml"));

        Directory.CreateDirectory(output);
        File.WriteAllText(Path.Combine(output, Stylesheet), Style());
        var front = Front(title, chapters, download);
        File.WriteAllText(Path.Combine(output, FrontPage), Layout(title, title, Contents(summary, null), front));

        for (var at = 0; at < chapters.Count; at++)
        {
            var chapter = chapters[at];
            var markdown = File.ReadAllText(Path.Combine(source, chapter.File));
            var main = new StringBuilder();
            main.Append(Html(markdown));
            main.Append(Turns(chapters, at));
            var page = Layout($"{chapter.Title} - {title}", title, Contents(summary, chapter.File), main.ToString());
            File.WriteAllText(Path.Combine(output, chapter.Page), page);
        }
    }

    /// <summary>The `title` line of book.toml, or a plain name when it has none.</summary>
    private static string Title(string toml)
    {
        const string key = "title";
        foreach (var line in File.ReadLines(toml))
        {
            var parts = line.Split('=', 2, StringSplitOptions.TrimEntries);
            if (parts.Length == 2 && parts[0] == key)
            {
                return parts[1].Trim('"');
            }
        }

        return "The CkLang Book";
    }

    /// <summary>A chapter's markdown as HTML, its links to other chapters turned to their pages.</summary>
    private static string Html(string markdown)
    {
        var document = Markdown.Parse(markdown, Pipeline);
        foreach (var link in document.Descendants<LinkInline>())
        {
            link.Url = PageOf(link.Url);
        }

        using var writer = new StringWriter();
        var renderer = new HtmlRenderer(writer);
        Pipeline.Setup(renderer);
        renderer.ObjectRenderers.ReplaceOrAdd<CodeBlockRenderer>(new FenceRenderer());
        renderer.Render(document);
        return writer.ToString();
    }

    /// <summary>A link to a chapter's markdown, `05-functions.md#closures`, as a link to its page; any other link as it is.</summary>
    private static string? PageOf(string? url)
    {
        if (url is null || url.Contains("://", StringComparison.Ordinal))
        {
            return url;
        }

        var hash = url.IndexOf('#', StringComparison.Ordinal);
        var file = url;
        var anchor = string.Empty;
        if (hash >= 0)
        {
            file = url[..hash];
            anchor = url[hash..];
        }

        if (!file.EndsWith(".md", StringComparison.Ordinal))
        {
            return url;
        }

        return Path.ChangeExtension(file, ".html") + anchor;
    }

    private static string Front(string title, IReadOnlyList<Chapter> chapters, Download? download)
    {
        var html = new StringBuilder();
        html.Append($"<h1>{Encode(title)}</h1>\n");
        if (chapters.Count > 0)
        {
            var first = chapters[0];
            html.Append($"<p class=\"start\"><a href=\"{Encode(first.Page)}\">Start reading: {Encode(first.Title)}</a></p>\n");
        }

        if (download is not null)
        {
            html.Append(DownloadSection(chapters, download));
        }

        return html.ToString();
    }

    private static string DownloadSection(IReadOnlyList<Chapter> chapters, Download download)
    {
        var html = new StringBuilder();
        html.Append("<section class=\"download\">\n<h2>Download ckc</h2>\n");
        html.Append($"<p><a href=\"{Encode(download.File)}\">{Encode(download.File)}</a>: the CkLang compiler for Linux on x86-64, ");
        html.Append($"built from commit <code>{Encode(download.Commit)}</code>.</p>\n");
        var install = chapters.FirstOrDefault(chapter => chapter.File == GettingStarted);
        if (install is not null)
        {
            html.Append($"<p><a href=\"{Encode(install.Page)}{InstallAnchor}\">{Encode(install.Title)}</a> shows how to install it.</p>\n");
        }

        html.Append("</section>\n");
        return html.ToString();
    }

    /// <summary>The links to the written chapters before and after the one at <paramref name="at"/>.</summary>
    private static string Turns(IReadOnlyList<Chapter> chapters, int at)
    {
        var html = new StringBuilder();
        html.Append("<nav class=\"turns\">");
        if (at > 0)
        {
            var previous = chapters[at - 1];
            html.Append($"<a class=\"previous\" href=\"{Encode(previous.Page)}\">{Encode(previous.Title)}</a>");
        }

        if (at + 1 < chapters.Count)
        {
            var next = chapters[at + 1];
            html.Append($"<a class=\"next\" href=\"{Encode(next.Page)}\">{Encode(next.Title)}</a>");
        }

        html.Append("</nav>\n");
        return html.ToString();
    }

    private static string Contents(Summary summary, string? current)
    {
        return $"<nav class=\"contents\">\n<a class=\"home\" href=\"{FrontLink}\">Contents</a>\n{List(summary, current)}</nav>\n";
    }

    /// <summary>Every part and its entries; a draft is shown but links nowhere, and the current chapter is marked.</summary>
    private static string List(Summary summary, string? current)
    {
        var html = new StringBuilder();
        foreach (var part in summary.Parts)
        {
            html.Append($"<p class=\"part\">{Encode(part.Title)}</p>\n<ol>\n");
            foreach (var entry in part.Entries)
            {
                html.Append(Item(entry, current));
            }

            html.Append("</ol>\n");
        }

        return html.ToString();
    }

    private static string Item(Entry entry, string? current)
    {
        if (entry.File is null)
        {
            return $"<li class=\"draft\">{Encode(entry.Title)}</li>\n";
        }

        var chapter = new Chapter(entry.Title, entry.File);
        var link = $"<a href=\"{Encode(chapter.Page)}\">{Encode(chapter.Title)}</a>";
        if (entry.File == current)
        {
            return $"<li class=\"current\">{link}</li>\n";
        }

        return $"<li>{link}</li>\n";
    }

    private static string Layout(string pageTitle, string bookTitle, string contents, string main)
    {
        return $"""
            <!DOCTYPE html>
            <html lang="en">
            <head>
            <meta charset="utf-8">
            <meta name="viewport" content="width=device-width, initial-scale=1">
            <title>{Encode(pageTitle)}</title>
            <link rel="stylesheet" href="{Stylesheet}">
            </head>
            <body>
            <header><a href="{FrontLink}">{Encode(bookTitle)}</a></header>
            {contents}
            <main>
            {main}
            </main>
            </body>
            </html>

            """;
    }

    private static string Style()
    {
        using var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("CkLang.Book.style.css")
            ?? throw new InvalidOperationException("ckbook carries no style.css");
        using var reader = new StreamReader(stream);
        return reader.ReadToEnd();
    }

    private static string Encode(string text) => WebUtility.HtmlEncode(text);
}
