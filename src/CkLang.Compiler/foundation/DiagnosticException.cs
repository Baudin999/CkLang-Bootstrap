namespace CkLang.Compiler.Foundation;

/// <summary>
/// Stops a phase at its first error and carries its diagnostic. Only the boundary catches it, the driver or the CLI.
/// A caller holding a node passes the node's file and span, and <paramref name="code"/> only where the book names one.
/// </summary>
public sealed class DiagnosticException(Diagnostic diagnostic) : Exception(diagnostic.Message)
{
    public DiagnosticException(SourceText file, TextSpan span, string message, string help, string? code = null)
        : this(new Diagnostic(file, span, code, message, help))
    {
    }

    public Diagnostic Diagnostic { get; } = diagnostic;
}
