using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler;

/// <summary>Stops a phase at its first error. Every phase catches it at its own boundary and hands back the diagnostic.</summary>
public sealed class DiagnosticException : Exception
{
    public DiagnosticException(SourceText file, TextSpan span, string? code, string message, string help)
        : base(message)
    {
        Diagnostic = new Diagnostic(file, span, code, message, help);
    }

    /// <summary>An error with no code, pointing at a whole node.</summary>
    public DiagnosticException(Node node, string message, string help)
        : this(node.File, node.Span, null, message, help)
    {
    }

    public Diagnostic Diagnostic { get; }
}
