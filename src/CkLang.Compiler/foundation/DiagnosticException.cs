namespace CkLang.Compiler.Foundation;

/// <summary>Stops a phase at its first error. Every phase catches it at its own boundary and hands back the diagnostic.</summary>
public sealed class DiagnosticException : Exception
{
    public DiagnosticException(SourceText file, TextSpan span, string? code, string message, string help)
        : base(message)
    {
        Diagnostic = new Diagnostic(file, span, code, message, help);
    }

    /// <summary>An error with no code. A caller holding a node passes the node's file and span.</summary>
    public DiagnosticException(SourceText file, TextSpan span, string message, string help)
        : this(file, span, null, message, help)
    {
    }

    public Diagnostic Diagnostic { get; }
}
