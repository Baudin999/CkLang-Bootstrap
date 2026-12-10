using System.Text;

namespace CkLang.IDE.Server;

/// <summary>
/// What the book's appendix of diagnostics, book/src/19-diagnostics.md, says of each code, which travels beside the IDE:
/// the row of its table that says what the code means, and each section that shows a program it refuses, by its title
/// and its markdown. The book is the one explanation of a code; the IDE reads it and words nothing of its own.
/// </summary>
public sealed class Explanations(IReadOnlyList<string> lines)
{
    private const char Cell = '|';
    private const char Escape = '\\';
    private const string Section = "### ";
    private const string Heading = "#";
    private const string TitleStart = ": ";

    /// <summary>The appendix at <paramref name="path"/>, or null when it is not there, which is a broken install.</summary>
    public static Explanations? Read(string path)
    {
        if (!File.Exists(path))
        {
            return null;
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
            if (line.StartsWith($"{Section}{code}{TitleStart}", StringComparison.Ordinal))
            {
                sections.Add(new SectionView(line[(Section.Length + code.Length + TitleStart.Length)..], Body(i + 1)));
                continue;
            }

            if (!line.StartsWith(Cell))
            {
                continue;
            }

            var row = Cells(line);
            if (row.Count < 3)
            {
                continue;
            }

            var codeCell = row[1].Trim();
            if (codeCell != code)
            {
                continue;
            }

            meaning = row[2].Trim();
        }

        if (meaning is null)
        {
            return null;
        }

        return new ExplanationView(code, meaning, sections);
    }

    /// <summary>
    /// The cells of a table row, split at each `|` the row does not escape, with each `\|` read as the `|` it writes:
    /// `| E0993 | `\|&gt; scale(2)` |` holds the cells before the first `|`, `E0993`, `` `|&gt; scale(2)` `` and the
    /// empty one after the last.
    /// </summary>
    private static List<string> Cells(string line)
    {
        var cells = new List<string>();
        var cell = new StringBuilder();
        for (var at = 0; at < line.Length; at++)
        {
            var character = line[at];
            var escaped = character == Escape && at + 1 < line.Length && line[at + 1] == Cell;
            if (escaped)
            {
                cell.Append(Cell);
                at++;
                continue;
            }

            if (character == Cell)
            {
                cells.Add(cell.ToString());
                cell.Clear();
                continue;
            }

            cell.Append(character);
        }

        cells.Add(cell.ToString());
        return cells;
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
