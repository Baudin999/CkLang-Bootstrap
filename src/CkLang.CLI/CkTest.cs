using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.CLI;

/// <summary>
/// A compiler test read into memory, in the format tests/cktest/README.md defines: each `# page: /path` section is a
/// file of the project, a page under `/stdlib/` replaces that stdlib unit, and the `# trap`, `# refusals`, `# warnings`
/// and `# expected:` sections hold one line each. A section runs to the next header, and a page loses its trailing
/// blank lines. This is the one reader of the format.
/// </summary>
public sealed class CkTest
{
    private const string Extension = ".cktest";
    private const string PageHeader = "# page: /";
    private const string TrapHeader = "# trap";
    private const string RefusalsHeader = "# refusals";
    private const string WarningsHeader = "# warnings";
    private const string ExpectedHeader = "# expected:";
    private const string StdlibFolder = "stdlib/";
    private const char Separator = '/';
    private const char NewLine = '\n';

    private CkTest(string name, IReadOnlyDictionary<string, string> pages, IReadOnlyList<string> traps, IReadOnlyList<string>? refusals,
        IReadOnlyList<string> warnings, IReadOnlyList<string> expected)
    {
        Name = name;
        Pages = pages;
        Traps = traps;
        Refusals = refusals;
        Warnings = warnings;
        Expected = expected;
    }

    /// <summary>The test's name: its path under the tests directory, without the extension.</summary>
    public string Name { get; }

    /// <summary>Every page by its path, without the leading `/`.</summary>
    public IReadOnlyDictionary<string, string> Pages { get; }

    /// <summary>The lines of the `# trap` sections.</summary>
    public IReadOnlyList<string> Traps { get; }

    /// <summary>The lines of the `# refusals` sections, or null when the test has none.</summary>
    public IReadOnlyList<string>? Refusals { get; }

    /// <summary>The lines of the `# warnings` sections, empty when the test has none: its program then gets no warning.</summary>
    public IReadOnlyList<string> Warnings { get; }

    /// <summary>The lines of the `# expected:` sections.</summary>
    public IReadOnlyList<string> Expected { get; }

    /// <summary>The project: every page directly under `/`, by the test's name, each read into <paramref name="map"/>.</summary>
    public SourceTree Project(SourceMap map) => SourceTree.Memory(Name, Pages.Where(page => !page.Key.Contains(Separator)).ToDictionary(), map);

    /// <summary>The units the test's `/stdlib/` pages replace, by file name; empty when it replaces none.</summary>
    public IReadOnlyDictionary<string, string> StdlibPages => Pages
        .Where(page => page.Key.StartsWith(StdlibFolder, StringComparison.Ordinal) && !page.Key[StdlibFolder.Length..].Contains(Separator))
        .ToDictionary(page => page.Key[StdlibFolder.Length..], page => page.Value);

    /// <summary>
    /// The stdlib the test checks against: <paramref name="stdlib"/>, or its units with the test's `/stdlib/` pages in
    /// their place, parsed for this test alone. Null when a page is refused into <paramref name="sink"/>.
    /// </summary>
    public Stdlib? Over(Stdlib stdlib, ErrorSink sink)
    {
        var pages = StdlibPages;
        return pages.Count == 0 ? stdlib : Stdlib.Load(stdlib.Tree.With(pages), sink);
    }

    /// <summary>
    /// The run a compiler test speaks of: the run of its one `test fn`, which calls main, when it holds one, and else
    /// the run of main, for a test that only checks. A test holds at most one `test fn`, the one run its lines speak of;
    /// more is refused into <paramref name="sink"/>, and answers null.
    /// </summary>
    public static Rooted? Started(CheckedProject project, ErrorSink sink)
    {
        if (project.Tests is not [var only, ..] tests)
        {
            return Rooted.AtMain(project);
        }

        if (tests.Count > 1)
        {
            sink.Report($"a compiler test holds one `test fn`, the run its lines speak of, and this one holds {tests.Count}");
            return null;
        }

        return new Rooted(project, only);
    }

    public static bool Is(string path) => path.EndsWith(Extension, StringComparison.Ordinal) && File.Exists(path);

    /// <summary>The name of a test file given alone: its path without the extension.</summary>
    public static string NameOf(string file) => file[..^Extension.Length];

    /// <summary>Every test file under <paramref name="directory"/>, in ordinal order, by its name there.</summary>
    public static IEnumerable<(string File, string Name)> Under(string directory) =>
        Directory.EnumerateFiles(directory, "*" + Extension, SearchOption.AllDirectories)
            .Order(StringComparer.Ordinal)
            .Select(file => (file, NameOf(Path.GetRelativePath(directory, file))));

    /// <summary>The page as a source file of <paramref name="map"/>, its path under the test's name.</summary>
    public SourceText Page(string path, SourceMap map) => map.Add(Path.Combine(Name, path), Pages[path]);

    public static CkTest Read(string file, string name)
    {
        var pages = new Dictionary<string, string>(StringComparer.Ordinal);
        var traps = new List<string>();
        List<string>? refusals = null;
        var warnings = new List<string>();
        var expected = new List<string>();
        string? page = null;
        var body = new List<string>();
        List<string>? section = null;
        foreach (var line in File.ReadLines(file))
        {
            if (line.StartsWith(PageHeader, StringComparison.Ordinal) || line == TrapHeader || line == RefusalsHeader || line == WarningsHeader
                || line == ExpectedHeader)
            {
                Flush(pages, page, body);
                page = line.StartsWith(PageHeader, StringComparison.Ordinal) ? line[PageHeader.Length..] : null;
                section = page is not null ? body
                    : line == TrapHeader ? traps
                    : line == RefusalsHeader ? refusals ??= []
                    : line == WarningsHeader ? warnings
                    : expected;
            }
            else
            {
                section?.Add(line);
            }
        }

        Flush(pages, page, body);
        return new CkTest(name, pages, traps, refusals, warnings, expected);
    }

    /// <summary>Ends a page: its lines joined, the trailing blank lines folded into its last line break.</summary>
    private static void Flush(Dictionary<string, string> pages, string? page, List<string> body)
    {
        if (page is not null)
        {
            var text = string.Concat(body.Select(line => line + NewLine));
            pages[page] = text.Length == 0 ? text : text.TrimEnd(NewLine) + NewLine;
        }

        body.Clear();
    }
}
