namespace CkLang.CLI;

/// <summary>
/// Unpacks a compiler test into a scratch directory under the working directory, in the format tests/cktest/README.md
/// defines: each `# page: /path` section becomes a file of the project, and a page under `/stdlib/` replaces that
/// stdlib unit. `# trap` and `# expected:` end a page and are not written.
/// </summary>
public static class CkTest
{
    /// <summary>The prefix of every scratch directory; `.gitignore` names it.</summary>
    private const string ScratchPrefix = ".ckc-run-";

    private const string Extension = ".cktest";
    private const string PageHeader = "# page: /";
    private const string TrapHeader = "# trap";
    private const string ExpectedHeader = "# expected:";
    private const string StdlibFolder = "stdlib";
    private const char NewLine = '\n';
    private const string HexFormat = "N";

    public static bool Is(string path) => path.EndsWith(Extension, StringComparison.Ordinal) && File.Exists(path);

    /// <summary>A new, empty scratch directory under the working directory.</summary>
    public static string Scratch() =>
        Directory.CreateDirectory(Path.Combine(Directory.GetCurrentDirectory(), ScratchPrefix + Guid.NewGuid().ToString(HexFormat))).FullName;

    /// <summary>Writes the test's pages into <paramref name="scratch"/>; answers the project directory and its stdlib.</summary>
    public static (string Project, string Stdlib) Unpack(string file, string scratch, string stdlib)
    {
        var project = Path.Combine(scratch, Path.GetFileNameWithoutExtension(file));
        string? page = null;
        var body = new List<string>();
        foreach (var line in File.ReadLines(file))
        {
            if (IsHeader(line))
            {
                Write(page, body);
                page = line.StartsWith(PageHeader, StringComparison.Ordinal) ? Path.Combine(project, line[PageHeader.Length..]) : null;
                body.Clear();
            }
            else if (page is not null)
            {
                body.Add(line);
            }
        }

        Write(page, body);
        return (project, Stdlib(project, scratch, stdlib));
    }

    private static bool IsHeader(string line) =>
        line.StartsWith(PageHeader, StringComparison.Ordinal) || line == TrapHeader || line == ExpectedHeader;

    /// <summary>A page loses its trailing blank lines.</summary>
    private static void Write(string? page, List<string> body)
    {
        if (page is null)
        {
            return;
        }

        var kept = body.Count;
        while (kept > 0 && body[kept - 1].Length == 0)
        {
            kept--;
        }

        Directory.CreateDirectory(Path.GetDirectoryName(page)!);
        File.WriteAllText(page, string.Concat(body.Take(kept).Select(line => line + NewLine)));
    }

    /// <summary>The stdlib with the test's `/stdlib/` pages laid over it, or the stdlib itself when it has none.</summary>
    private static string Stdlib(string project, string scratch, string stdlib)
    {
        var pages = Path.Combine(project, StdlibFolder);
        if (!Directory.Exists(pages))
        {
            return stdlib;
        }

        var merged = Directory.CreateDirectory(Path.Combine(scratch, StdlibFolder)).FullName;
        foreach (var unit in Directory.GetFiles(stdlib).Concat(Directory.GetFiles(pages)))
        {
            File.Copy(unit, Path.Combine(merged, Path.GetFileName(unit)), overwrite: true);
        }

        return merged;
    }
}
