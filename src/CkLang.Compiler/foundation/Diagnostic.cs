namespace CkLang.Compiler.Foundation;

/// <summary>
/// One error, first class: whose fault it is, where it is, what is wrong, and what to do about it. <see cref="At"/>
/// names the place, which the <see cref="ErrorSink"/> resolves; only a defect of the compiler met where no node was
/// being worked on has none. <see cref="Code"/> names the error in the book, which explains it: every refusal of the
/// program and every warning has one. Only a defect of the compiler and an error with no place in a source file, a
/// failing tool, are known by their message alone.
/// </summary>
public sealed record Diagnostic(DiagnosticKind Kind, SourceId? At, string? Code, string Message, string Help)
{
    /// <summary>A refusal of the program at <paramref name="at"/>.</summary>
    public static Diagnostic Refusal(SourceId at, string message, string help, string code) =>
        new(DiagnosticKind.Program, at, code, message, help);
}
