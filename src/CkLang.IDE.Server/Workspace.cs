using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.IDE.Server;

/// <summary>
/// The project the IDE edits: its folder, the stdlib it compiles against, compiled once, and the last full compile,
/// which a save runs. Every answer is the compiler's: the lexer's classes on every edit, the diagnostics of the one
/// sink of a compile, and the memory layout of what the source names at a place and the assembly of the function there.
/// The workspace decides nothing.
/// </summary>
public sealed class Workspace(string folder, CompiledStdlib stdlib)
{
    private const char Hidden = '.';
    private const char FolderSeparator = '/';
    private const string NotLaidOut = "the last save did not compile, so the compiler laid nothing out";
    private const string NotEmitted = "the last save did not compile, so the compiler emitted no assembly";

    /// <summary>The last full compile, checked and started at `main`, which reached the lowering into LIR; null when it was refused.</summary>
    private Rooted? _last;

    /// <summary>How many diagnostics the last compile's sink held when it ended: what a later step reports comes after.</summary>
    private int _compiled;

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
    /// LIR, into a sink of its own over the stdlib, and keeps what the sink holds in <see cref="Diagnostics"/>. The
    /// sink's map holds the project's files and places and goes with the compile the next one replaces, so a save does
    /// not grow the stdlib's map.
    /// </summary>
    public void Compile()
    {
        var sink = stdlib.CompileSink();
        _last = Boundary.Run(sink, () => Lower(sink));
        _compiled = sink.Count;
        Diagnostics = Views(sink);
    }

    /// <summary>
    /// The memory of what the source names at <paramref name="line"/> and <paramref name="column"/> of the file named
    /// <paramref name="name"/>, as the last compile laid it out, a function's frame with its call stack, or why there is
    /// none.
    /// </summary>
    public MemoryView Memory(string name, int line, int column)
    {
        if (_last is not { } last)
        {
            return MemoryView.Without(NotLaidOut);
        }

        if (last.Lowering() is not { } lowering)
        {
            return MemoryView.Without(NotLaidOut);
        }

        var sink = last.Project.Sink;
        var mark = sink.Count;
        var map = Boundary.Run(sink, () => last.Project.MemoryAt(lowering, last.Root, name, line, column));
        if (map is null)
        {
            return MemoryView.Without("the compiler could not lay it out", Views(sink, sink.Since(mark)));
        }

        if (map.Entries.Count == 0)
        {
            return MemoryView.Without("nothing here is laid out: no record or data type, and no function with a frame of its own");
        }

        return new MemoryView(map.Entries, map.TypesByIndex, string.Empty, []);
    }

    /// <summary>
    /// The assembly of the function the source names at <paramref name="line"/> and <paramref name="column"/> of the
    /// file named <paramref name="name"/>, found as <see cref="Memory"/> finds its frame, from the binary the last
    /// compile emits, as `ckc assembly` prints it; or why there is none.
    /// </summary>
    public AssemblyView Assembly(string name, int line, int column)
    {
        if (_last is not { } last)
        {
            return AssemblyView.Without(string.Empty, NotEmitted);
        }

        if (last.Lowering() is not { } lowering)
        {
            return AssemblyView.Without(string.Empty, NotEmitted);
        }

        if (last.Emitted() is not { } assembly)
        {
            var sink = last.Project.Sink;
            return AssemblyView.Without(string.Empty, "the compiler could not emit the program", Views(sink, sink.Since(_compiled)));
        }

        var code = last.Project.AssemblyAt(lowering, assembly, name, line, column);
        if (code.Missing is { } missing)
        {
            return AssemblyView.Without(code.Label, missing);
        }

        return new AssemblyView(code.Label, code.Text, string.Empty, []);
    }

    /// <summary>The project checked, started at `main` and lowered into LIR, as `ckc check` runs it; null when a phase refuses it.</summary>
    private Rooted? Lower(ErrorSink sink)
    {
        stdlib.ReportTo(sink);
        if (Rooted.Load(folder, folder, stdlib, sink, PhaseClock.Unmeasured) is not { } rooted)
        {
            return null;
        }

        if (rooted.Lowering() is null)
        {
            return null;
        }

        return rooted;
    }

    private IReadOnlyList<DiagnosticView> Views(ErrorSink sink) => Views(sink, sink.Diagnostics);

    private IReadOnlyList<DiagnosticView> Views(ErrorSink sink, IReadOnlyList<Diagnostic> diagnostics) =>
        [.. diagnostics.Select(diagnostic => DiagnosticView.Of(diagnostic, sink, NameOf))];
}
