namespace CkLang.Compiler.Foundation;

/// <summary>
/// The one place every error of a compile goes, from the lexer to the emitter: each phase reports into the sink the
/// driver hands it, and the CLI and the IDE read it. A diagnostic names its place by a <see cref="SourceId"/>, which the
/// sink resolves through its <see cref="SourceMap"/>. The sink holds one diagnostic per message at a place. A phase that
/// refuses what an earlier phase refused at the very place says more, as the checker does by the types the resolver did
/// not know, so its diagnostic takes the place of the earlier one. A defect of the compiler is reported here too, of
/// its own kind, at the node the phase was working on.
/// </summary>
public sealed class ErrorSink(SourceMap map)
{
    private readonly List<(Diagnostic Diagnostic, int Phase)> _reported = [];
    private int _phase;
    private SourceId? _working;

    /// <summary>Whether any diagnostic was reported.</summary>
    public bool Failed => _reported.Count > 0;

    /// <summary>Whether a defect of the compiler was reported, which fails every build and every test run.</summary>
    public bool Defective => _reported.Any(entry => entry.Diagnostic.Kind == DiagnosticKind.Compiler);

    /// <summary>
    /// Every diagnostic, in source order: by the order the map read their files, then by where each starts, then as
    /// reported. A defect met where no node was being worked on comes last.
    /// </summary>
    public IReadOnlyList<Diagnostic> Diagnostics =>
    [
        .. _reported.Select((entry, index) => (entry.Diagnostic, Place: Place(entry.Diagnostic), index))
            .OrderBy(entry => entry.Place?.File.Order ?? int.MaxValue)
            .ThenBy(entry => entry.Place?.Span.Start ?? 0)
            .ThenBy(entry => entry.index)
            .Select(entry => entry.Diagnostic),
    ];

    /// <summary>The map every file of the compile is read into, so each id the sink holds resolves through it.</summary>
    public SourceMap Map => map;

    /// <summary>The file, the span and the text <paramref name="id"/> names.</summary>
    public SourcePlace Resolve(SourceId id) => map.Resolve(id);

    /// <summary>Begins the next phase: what it reports at the very place an earlier phase reported takes that one's place.</summary>
    public void BeginPhase() => _phase++;

    /// <summary>Marks <paramref name="at"/> as the node the phase works on now, where a defect it hits is reported; null for none.</summary>
    public void Working(SourceId? at) => _working = at;

    /// <summary>Reports <paramref name="diagnostic"/>, unless the sink holds its message at its place already.</summary>
    public void Report(Diagnostic diagnostic)
    {
        if (_reported.Any(entry => entry.Diagnostic.Message == diagnostic.Message && entry.Diagnostic.At == diagnostic.At))
        {
            return;
        }

        if (Place(diagnostic) is { } place)
        {
            _reported.RemoveAll(entry => entry.Phase < _phase && Place(entry.Diagnostic) is { } earlier
                && earlier.File == place.File && earlier.Span.Start == place.Span.Start);
        }

        _reported.Add((diagnostic, _phase));
    }

    /// <summary>Reports a refusal of the program at <paramref name="at"/>, and <paramref name="code"/> only where the book names one.</summary>
    public void Report(SourceId at, string message, string help, string? code = null) => Report(Diagnostic.Refusal(at, message, help, code));

    /// <summary>Reports a refusal at <paramref name="at"/> and answers the stop of the phase that cannot go on from it.</summary>
    public ReportedRefusal Refuse(SourceId at, string message, string help, string? code = null)
    {
        Report(at, message, help, code);
        return new ReportedRefusal();
    }

    /// <summary>Reports <paramref name="defect"/>, a state the compiler should never reach, at the node the phase was working on; its help is the stack trace.</summary>
    public void Report(Exception defect) =>
        Report(new Diagnostic(DiagnosticKind.Compiler, _working, null, $"{defect.GetType().Name}: {defect.Message}", defect.ToString()));

    private SourcePlace? Place(Diagnostic diagnostic) => diagnostic.At is { } at ? Resolve(at) : null;
}
