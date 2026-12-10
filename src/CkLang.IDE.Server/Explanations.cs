namespace CkLang.IDE.Server;

/// <summary>
/// What the book's appendix of diagnostics, book/src/18-diagnostics.md, says of each code, which travels beside the IDE:
/// the row of its table that says what the code means, and each section that shows a program it refuses, by its title
/// and its markdown. The book is the one explanation of a code; the IDE reads it and words nothing of its own.
/// </summary>
public sealed class Explanations(IReadOnlyList<string> lines)
{
    private const string Cell = "|";
    private const string Section = "### ";
    private const string Heading = "#";
    private const string TitleStart = ": ";

    /// <summary>The appendix at <paramref name="path"/>, or one that explains nothing when it is not there.</summary>
    public static Explanations Read(string path)
    {
        if (!File.Exists(path))
        {
            return new Explanations([]);
        }

        return new Explanations(File.ReadAllLines(path));
    }

    /// <summary>What the appendix says of <paramref name="code"/>, or null when its table has no row of it.</summary>
    public ExplanationView? Of(string code)
    {
        string? meaning = null;
        var sections = new List<SectionView>();
        for (var i = 0; i < lines.Count; i++)
        {
            var line = lines[i];
            var cells = line.Split(Cell);
            if (line.StartsWith(Cell, StringComparison.Ordinal) && cells.Length > 2 && cells[1].Trim() == code)
            {
                meaning = cells[2].Trim();
                continue;
            }

            if (line.StartsWith($"{Section}{code}{TitleStart}", StringComparison.Ordinal))
            {
                sections.Add(new SectionView(line[(Section.Length + code.Length + TitleStart.Length)..], Body(i + 1)));
            }
        }

        if (meaning is null)
        {
            return null;
        }

        return new ExplanationView(code, meaning, sections);
    }

    /// <summary>The markdown from line <paramref name="start"/> to the next heading, its blank lines at both ends trimmed.</summary>
    private string Body(int start)
    {
        var end = start;
        while (end < lines.Count && !lines[end].StartsWith(Heading, StringComparison.Ordinal))
        {
            end++;
        }

        return string.Join('\n', lines.Skip(start).Take(end - start)).Trim('\n');
    }
}
