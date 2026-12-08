namespace CkLang.Compiler.Foundation;

/// <summary>
/// The one place every error of a compile goes, from the lexer to the emitter: each phase reports into the sink the
/// driver hands it, and the CLI and the IDE read it. A diagnostic names its place by a <see cref="SourceId"/>, which the
/// sink resolves through its <see cref="SourceMap"/>. The sink holds every distinct diagnostic at a place: several errors
/// on one token or span all reach the user, and only an exact duplicate, the same code and message at the same place,
/// is dropped. A defect of the compiler is reported here too, of its own kind, at the node the phase was working on,
/// and so is a warning, which fails nothing.
/// </summary>
public sealed class ErrorSink(SourceMap map)
{
    private readonly List<Diagnostic> _reported = [];
    private readonly List<Diagnostic> _held = [];

    /// <summary>Whether a diagnostic that fails the compile was reported: any but a warning.</summary>
    public bool Failed => _reported.Any(diagnostic => diagnostic.Kind != DiagnosticKind.Warning);

    /// <summary>Whether a defect of the compiler was reported, which fails every build and every test run.</summary>
    public bool Defective => _reported.Any(diagnostic => diagnostic.Kind == DiagnosticKind.Compiler);

    /// <summary>
    /// The node a phase works on now, the innermost <see cref="Within{T}"/> open: each MIR and LIR node a lowering makes
    /// takes it as its source, and a defect is reported at it. Null outside every node.
    /// </summary>
    public SourceId? Working { get; private set; }

    /// <summary>
    /// Every diagnostic, in source order: by the order the map read their files, then by where each starts, then as
    /// reported. One with no place in a source file comes last.
    /// </summary>
    public IReadOnlyList<Diagnostic> Diagnostics =>
    [
        .. _reported.Select((diagnostic, index) => (diagnostic, Place: Place(diagnostic), index))
            .OrderBy(entry => entry.Place?.File.Order ?? int.MaxValue)
            .ThenBy(entry => entry.Place?.Span.Start ?? 0)
            .ThenBy(entry => entry.index)
            .Select(entry => entry.diagnostic),
    ];

    /// <summary>The map every file of the compile is read into, so each id the sink holds resolves through it.</summary>
    public SourceMap Map => map;

    /// <summary>The file, the span and the text <paramref name="id"/> names.</summary>
    public SourcePlace Resolve(SourceId id) => map.Resolve(id);

    /// <summary>
    /// What <paramref name="work"/> answers, worked on at <paramref name="at"/>, or outside every node when it is null.
    /// The node around it is restored once it answers. A throw leaves <see cref="Working"/> at the node it was thrown in,
    /// so the driver's boundary reports a defect there; the boundary restores the node around the phase.
    /// </summary>
    public T Within<T>(SourceId? at, Func<T> work)
    {
        var outer = Working;
        Working = at;
        var answer = work();
        Working = outer;
        return answer;
    }

    /// <summary><paramref name="work"/>, worked on at <paramref name="at"/>, as <see cref="Within{T}"/>.</summary>
    public void Within(SourceId? at, Action work) => Within(at, () =>
    {
        work();
        return true;
    });

    /// <summary>Puts <see cref="Working"/> back at <paramref name="outer"/>, the node around work that threw; only the driver does, where it catches.</summary>
    public void Restore(SourceId? outer) => Working = outer;

    /// <summary>Reports <paramref name="diagnostic"/>, unless the sink holds its code and message at its place already.</summary>
    public void Report(Diagnostic diagnostic)
    {
        if (_reported.Any(held => held.Code == diagnostic.Code && held.Message == diagnostic.Message && held.At == diagnostic.At))
        {
            return;
        }

        _reported.Add(diagnostic);
    }

    /// <summary>Reports a refusal of the program at <paramref name="at"/>, and <paramref name="code"/> only where the book names one.</summary>
    public void Report(SourceId at, string message, string help, string? code = null) => Report(Diagnostic.Refusal(at, message, help, code));

    /// <summary>Reports an error of the program with no place in a source file: a missing project or stdlib, a failing assembler or linker.</summary>
    public void Report(string message) => Report(new Diagnostic(DiagnosticKind.Program, null, null, message, string.Empty));

    /// <summary>Reports a warning at <paramref name="at"/>: the program builds, and what it does there may fail at run time.</summary>
    public void Warn(SourceId at, string message, string help, string code) =>
        Report(new Diagnostic(DiagnosticKind.Warning, at, code, message, help));

    /// <summary>
    /// Holds <paramref name="diagnostic"/>, a refusal that only follows from another: the stdlib naming a type the
    /// language answers with, which no stdlib unit declares, is refused where the program needs that type. It is reported
    /// only when the check ends and nothing else was refused, so it never cascades from the refusal it follows.
    /// </summary>
    public void Hold(Diagnostic diagnostic) => _held.Add(diagnostic);

    /// <summary>Whether the sink holds a refusal <see cref="Hold"/> keeps back.</summary>
    public bool Holding => _held.Count > 0;

    /// <summary>Reports every refusal the sink holds when nothing else was refused, the check being over.</summary>
    public void ReportHeld()
    {
        if (Failed)
        {
            return;
        }

        foreach (var diagnostic in _held)
        {
            Report(diagnostic);
        }
    }

    /// <summary>Reports a refusal at <paramref name="at"/> and answers the stop of the phase that cannot go on from it.</summary>
    public ReportedRefusal Refuse(SourceId at, string message, string help, string? code = null)
    {
        Report(at, message, help, code);
        return new ReportedRefusal();
    }

    /// <summary>
    /// Reports <paramref name="defect"/>, a state the compiler should never reach, at <paramref name="at"/>, the node
    /// being worked on, or with no place when none is known or the id names no place. Its help is the stack trace. It
    /// never throws.
    /// </summary>
    public void Report(Exception defect, SourceId? at) =>
        Report(new Diagnostic(DiagnosticKind.Compiler, at is { } id && map.Holds(id) ? id : null, null,
            $"{defect.GetType().Name}: {defect.Message}", defect.ToString()));

    private SourcePlace? Place(Diagnostic diagnostic) => diagnostic.At is { } at ? Resolve(at) : null;
}
