using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.IDE.Server;

/// <summary>
/// The project the IDE edits: its folder, the stdlib it compiles against, compiled once, and the last full compile,
/// which a save runs. Every answer is the compiler's: the lexer's classes on every edit, the diagnostics of the one
/// sink of a compile, and the memory layout of what the source declares at a place. The workspace decides nothing.
/// </summary>
public sealed class Workspace(string folder, CompiledStdlib stdlib)
{
    private const char Hidden = '.';
    private const char FolderSeparator = '/';

    /// <summary>The last full compile, from the parse to the lowering into LIR; null when it was refused.</summary>
    private Lowered? _last;

    /// <summary>What the last compile's sink held, warnings among it.</summary>
    public IReadOnlyList<DiagnosticView> Diagnostics { get; private set; } = [];

    /// <summary>The folder of the project, a full path.</summary>
    public string Folder => folder;

    /// <summary>
    /// Every file of the folder, named by its path in it, its folders joined by `/`, in ordinal order; none that lies
    /// in a hidden folder or is hidden itself, as `.git`.
    /// </summary>
    public IReadOnlyList<string> Files()
    {
        var files = new List<string>();
        foreach (var path in Directory.EnumerateFiles(folder, "*", SearchOption.AllDirectories))
        {
            if (NameOf(path) is not { } name)
            {
                continue;
            }

            if (name.Split(FolderSeparator).Any(part => part.StartsWith(Hidden)))
            {
                continue;
            }

            files.Add(name);
        }

        files.Sort(StringComparer.Ordinal);
        return files;
    }

    /// <summary>The full path of the file named <paramref name="name"/> in the folder, or null when the name leads out of it.</summary>
    public string? PathOf(string name)
    {
        var path = Path.GetFullPath(name, folder);
        if (NameOf(path) is null)
        {
            return null;
        }

        return path;
    }

    /// <summary>The name of the file at <paramref name="path"/>, its path in the folder with its folders joined by `/`, or null when it lies outside the folder.</summary>
    public string? NameOf(string path)
    {
        if (!path.StartsWith(folder + Path.DirectorySeparatorChar, StringComparison.Ordinal))
        {
            return null;
        }

        return Path.GetRelativePath(folder, path).Replace(Path.DirectorySeparatorChar, FolderSeparator);
    }

    /// <summary>
    /// The classes of <paramref name="text"/>, the unsaved text of the file at <paramref name="path"/>, a path of
    /// <see cref="PathOf"/>, as the lexer reads it, and nothing else of the compiler: what runs on every edit. Its
    /// highlights are null when the lexer refuses the text, and the refusal is among its diagnostics.
    /// </summary>
    public (IReadOnlyList<Highlight>? Highlights, IReadOnlyList<DiagnosticView> Diagnostics) Lex(string path, string text)
    {
        var map = new SourceMap();
        var sink = new ErrorSink(map);
        var source = map.Add(path, text);
        var highlights = Boundary.Run(sink, () => Highlights.Of(source, sink));
        return (highlights, Views(sink));
    }

    /// <summary>Writes <paramref name="text"/> to the file at <paramref name="path"/>, a path of <see cref="PathOf"/>, then compiles the project, as <see cref="Compile"/> does.</summary>
    public void Save(string path, string text)
    {
        File.WriteAllText(path, text);
        Compile();
    }

    /// <summary>
    /// Compiles the project as `ckc check` does, every stage from the parse through the proofs to the lowering into
    /// LIR, into a sink of its own over the stdlib's map, and keeps what the sink holds in <see cref="Diagnostics"/>.
    /// </summary>
    public void Compile()
    {
        var sink = new ErrorSink(stdlib.Sink.Map);
        _last = Boundary.Run(sink, () => Lower(sink));
        Diagnostics = Views(sink);
    }

    /// <summary>
    /// The memory of what the source declares at <paramref name="line"/> and <paramref name="column"/> of the file
    /// named <paramref name="name"/>, as the last compile laid it out, or why there is none.
    /// </summary>
    public MemoryView Memory(string name, int line, int column)
    {
        if (_last is not { } last)
        {
            return MemoryView.Without("the last save did not compile, so the compiler laid nothing out");
        }

        var sink = last.Project.Sink;
        var mark = sink.Count;
        var map = Boundary.Run(sink, () => last.Project.MemoryAt(last.Lowering, last.Project.Main, name, line, column));
        if (map is null)
        {
            return MemoryView.Without("the compiler could not lay it out", Views(sink, sink.Since(mark)));
        }

        if (map.Entries.Count == 0)
        {
            return MemoryView.Without("no record or data type is declared here");
        }

        return new MemoryView(map.Entries, map.TypesByIndex, string.Empty, []);
    }

    private Lowered? Lower(ErrorSink sink)
    {
        stdlib.ReportTo(sink);
        if (Project.Load(folder, folder, stdlib, sink, PhaseClock.Unmeasured) is not { } project)
        {
            return null;
        }

        if (CheckedProject.Load(project) is not { } checkedProject)
        {
            return null;
        }

        if (Compilation.Lower(checkedProject) is not { } lowering)
        {
            return null;
        }

        return new Lowered(checkedProject, lowering);
    }

    private IReadOnlyList<DiagnosticView> Views(ErrorSink sink) => Views(sink, sink.Diagnostics);

    private IReadOnlyList<DiagnosticView> Views(ErrorSink sink, IReadOnlyList<Diagnostic> diagnostics) =>
        [.. diagnostics.Select(diagnostic => DiagnosticView.Of(diagnostic, sink, NameOf))];

    /// <summary>A compile that reached the lowering into LIR: the checked project and its lowering, which every layout is read from.</summary>
    private sealed record Lowered(CheckedProject Project, Lowering Lowering);
}
