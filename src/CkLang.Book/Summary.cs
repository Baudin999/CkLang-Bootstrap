using Markdig;
using Markdig.Syntax;
using Markdig.Syntax.Inlines;

namespace CkLang.Book;

/// <summary>One entry of SUMMARY.md: its title, and its file under src, or null for a draft not written yet.</summary>
public sealed record Entry(string Title, string? File);

/// <summary>A written chapter: its title, its markdown file under src, and the page it renders to.</summary>
public sealed record Chapter(string Title, string File)
{
    public string Page => Path.ChangeExtension(File, ".html");
}

/// <summary>A heading of SUMMARY.md and the entries listed under it.</summary>
public sealed record Part(string Title, IReadOnlyList<Entry> Entries);

/// <summary>
/// The book's plan as SUMMARY.md gives it: its parts in order, each with its entries in order. A heading followed by a
/// list is a part; a heading with no list after it, as `# Summary`, is the file's own title.
/// </summary>
public sealed class Summary(IReadOnlyList<Part> parts)
{
    public IReadOnlyList<Part> Parts { get; } = parts;

    /// <summary>Every chapter that has a file, in reading order.</summary>
    public IReadOnlyList<Chapter> Written()
    {
        var written = new List<Chapter>();
        foreach (var entry in Parts.SelectMany(part => part.Entries))
        {
            if (entry.File is null)
            {
                continue;
            }

            written.Add(new Chapter(entry.Title, entry.File));
        }

        return written;
    }

    public static Summary Read(string path)
    {
        var document = Markdown.Parse(File.ReadAllText(path));
        var parts = new List<Part>();
        var title = string.Empty;
        foreach (var block in document)
        {
            if (block is HeadingBlock heading)
            {
                title = Text(heading.Inline);
                continue;
            }

            if (block is ListBlock list)
            {
                parts.Add(new Part(title, Entries(list)));
            }
        }

        return new Summary(parts);
    }

    private static List<Entry> Entries(ListBlock list)
    {
        var entries = new List<Entry>();
        foreach (var item in list.Descendants<ListItemBlock>())
        {
            var link = item.Descendants<LinkInline>().FirstOrDefault();
            if (link is null)
            {
                continue;
            }

            var file = link.Url;
            if (string.IsNullOrEmpty(file))
            {
                file = null;
            }

            entries.Add(new Entry(Text(link), file));
        }

        return entries;
    }

    private static string Text(ContainerInline? inline)
    {
        if (inline is null)
        {
            return string.Empty;
        }

        return string.Concat(inline.Descendants<LiteralInline>().Select(literal => literal.Content.ToString()));
    }
}
