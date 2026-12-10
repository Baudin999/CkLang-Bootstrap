using System.Text;
using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.CLI;

/// <summary>
/// A compiler test read into memory, in the format tests/cktest/README.md defines: each `# page: /path` section is a
/// file of the project, a page under `/stdlib/` replaces that stdlib unit, and the `# refusals`, `# warnings` and
/// `# expected:` sections hold one line each, as the `# http` section does, a request and its answer on two. A `# stdin`
/// section holds the lines the program reads on its standard input, each with its line break, and a `# stdin, no final
/// line break` section the same but its last line, which it gives without one. A section runs to the next header, and a
/// page and a stdin section lose their trailing blank lines. A `# optimised` line asks for the optimisation passes,
/// which a compiler test runs without otherwise. This is the one reader of the format.
/// </summary>
public sealed class CkTest
{
    private const string Extension = ".cktest";
    private const string PageHeader = "# page: /";
    private const string RefusalsHeader = "# refusals";
    private const string WarningsHeader = "# warnings";
    private const string ExpectedHeader = "# expected:";
    private const string OptimisedHeader = "# optimised";
    private const string StdinHeader = "# stdin";
    private const string UnterminatedStdinHeader = "# stdin, no final line break";
    private const string HttpHeader = "# http";
    private const string StdlibFolder = "stdlib/";
    private const char Separator = '/';
    private const char NewLine = '\n';

    private CkTest(string name, IReadOnlyDictionary<string, string> pages, IReadOnlyList<string> refusals, IReadOnlyList<string> warnings,
        IReadOnlyList<string> expected, IReadOnlyList<string> http, bool optimised, byte[] input)
    {
        Http = http;
        Name = name;
        Pages = pages;
        Refusals = refusals;
        Warnings = warnings;
        Expected = expected;
        Optimised = optimised;
        Input = input;
    }

    /// <summary>The test's name: its path under the tests directory, without the extension.</summary>
    public string Name { get; }

    /// <summary>Every page by its path, without the leading `/`.</summary>
    public IReadOnlyDictionary<string, string> Pages { get; }

    /// <summary>The lines of the `# refusals` sections, empty when the test has none: its program then checks with no refusal.</summary>
    public IReadOnlyList<string> Refusals { get; }

    /// <summary>The lines of the `# warnings` sections, empty when the test has none: its program then gets no warning.</summary>
    public IReadOnlyList<string> Warnings { get; }

    /// <summary>
    /// The lines of the `# http` sections: each request, as `GET /hello`, then the answer it gets, its status and its
    /// body, as `200 Hello, world`. Empty when the test has none: its program then serves no request.
    /// </summary>
    public IReadOnlyList<string> Http { get; }

    /// <summary>The lines of the `# expected:` sections.</summary>
    public IReadOnlyList<string> Expected { get; }

    /// <summary>
    /// The bytes the program reads on its standard input, the end of its input after them: those of its stdin section,
    /// or none when it holds none.
    /// </summary>
    public byte[] Input { get; }

    /// <summary>
    /// Whether the test holds a `# optimised` line, which compiles it with the optimisation passes: only a test whose
    /// subject is an optimisation asks for them.
    /// </summary>
    public bool Optimised { get; }

    /// <summary>
    /// The project: every page but those under `/stdlib/`, in its folders as its path writes them, by the test's name,
    /// each read into <paramref name="map"/>.
    /// </summary>
    public SourceTree Project(SourceMap map) =>
        SourceTree.Memory(Name, Pages.Where(page => !page.Key.StartsWith(StdlibFolder, StringComparison.Ordinal)).ToDictionary(), map);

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
    /// The run a compiler test speaks of, compiled with the optimisation passes only when the test asks for them: the
    /// run of its one `test fn`, which calls main and its providers' mocks, when it holds one, and else the run of main,
    /// as `ckc run` runs it, with the real providers. A test holds at most one `test fn`, the one run its lines speak
    /// of; more is refused into
    /// <paramref name="sink"/>, and answers null.
    /// </summary>
    public Rooted? Started(CheckedProject loaded, ErrorSink sink)
    {
        var project = loaded with { Optimises = Optimised };
        if (project.Tests is not [var only, ..] tests)
        {
            return Rooted.AtMain(project);
        }

        if (tests.Count > 1)
        {
            sink.Report($"a compiler test holds one `test fn`, the run its lines speak of, and this one holds {tests.Count}", ErrorCodes.TestFnCount);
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
        var refusals = new List<string>();
        var warnings = new List<string>();
        var expected = new List<string>();
        var http = new List<string>();
        string? page = null;
        var body = new List<string>();
        var stdin = new List<string>();
        var unterminated = false;
        var sections = new Dictionary<string, List<string>>(StringComparer.Ordinal)
        {
            [RefusalsHeader] = refusals,
            [WarningsHeader] = warnings,
            [ExpectedHeader] = expected,
            [StdinHeader] = stdin,
            [UnterminatedStdinHeader] = stdin,
            [HttpHeader] = http,
        };
        List<string>? section = null;
        var optimised = false;
        foreach (var line in File.ReadLines(file))
        {
            if (line == OptimisedHeader)
            {
                Flush(pages, page, body);
                page = null;
                section = null;
                optimised = true;
                continue;
            }

            var paged = line.StartsWith(PageHeader, StringComparison.Ordinal);
            var opened = paged ? body : sections.GetValueOrDefault(line);
            if (opened is null)
            {
                section?.Add(line);
                continue;
            }

            Flush(pages, page, body);
            page = paged ? line[PageHeader.Length..] : null;
            section = opened;
            if (opened == stdin)
            {
                unterminated = line == UnterminatedStdinHeader;
            }
        }

        Flush(pages, page, body);
        return new CkTest(name, pages, refusals, warnings, expected, http, optimised, Bytes(stdin, unterminated));
    }

    /// <summary>
    /// The bytes of a stdin section's <paramref name="lines"/>, once its trailing blank lines are dropped: the lines in
    /// UTF-8, apart by a line break, and a last line break unless it is <paramref name="unterminated"/>.
    /// </summary>
    private static byte[] Bytes(List<string> lines, bool unterminated)
    {
        var kept = lines.Count;
        while (kept > 0 && lines[kept - 1].Length == 0)
        {
            kept--;
        }

        if (kept == 0)
        {
            return [];
        }

        var text = string.Join(NewLine, lines.Take(kept));
        if (!unterminated)
        {
            text += NewLine;
        }

        return Encoding.UTF8.GetBytes(text);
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
