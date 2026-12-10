namespace CkLang.Compiler.Foundation;

/// <summary>
/// One error, first class: whose fault it is, where it is, what is wrong, and what to do about it. <see cref="At"/>
/// names the place, which the <see cref="ErrorSink"/> resolves; only a defect of the compiler met where no node was
/// being worked on has none. <see cref="Code"/> names the error in the book, which explains it: every diagnostic has
/// one, a defect of the compiler and an error with no place in a source file included. <see cref="Message"/> is terse,
/// <see cref="Help"/> verbose, and <see cref="Reasons"/> holds the facts it rests on, each where the source states it.
/// </summary>
public sealed record Diagnostic(DiagnosticKind Kind, SourceId? At, string Code, string Message, string Help)
{
    /// <summary>What the compiler knew that led to it, in the order it was reasoned; none for a diagnostic that rests on no fact elsewhere.</summary>
    public IReadOnlyList<DiagnosticReason> Reasons { get; init; } = [];

    /// <summary>A refusal of the program at <paramref name="at"/>.</summary>
    public static Diagnostic Refusal(SourceId at, string message, string help, string code) =>
        new(DiagnosticKind.Program, at, code, message, help);

    /// <summary>A warning at <paramref name="at"/>: the program builds, and what it does there may fail at run time.</summary>
    public static Diagnostic Warning(SourceId at, string message, string help, string code) =>
        new(DiagnosticKind.Warning, at, code, message, help);
}
