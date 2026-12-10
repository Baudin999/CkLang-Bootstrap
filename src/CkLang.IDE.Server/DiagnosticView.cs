using CkLang.Compiler.Foundation;

namespace CkLang.IDE.Server;

/// <summary>
/// A diagnostic of the sink as the page shows it: the file of the project it names, by its path in the folder, or null
/// for one with no place in the project, as a stdlib's or a linker's; where it starts and ends, 1-based; whose fault it
/// is, its code and message, and <see cref="Text"/>, the diagnostic as `ckc --verbose` prints it, its source line,
/// caret and help among it.
/// </summary>
public sealed record DiagnosticView(string? File, int Line, int Column, int EndLine, int EndColumn, DiagnosticKind Kind, string Code, string Message,
    string Text)
{
    /// <summary>
    /// <paramref name="diagnostic"/>, which <paramref name="sink"/> holds, its file named as <paramref name="nameOf"/>
    /// names a path: by its path in the project's folder, or null outside it.
    /// </summary>
    public static DiagnosticView Of(Diagnostic diagnostic, ErrorSink sink, Func<string, string?> nameOf)
    {
        var text = DiagnosticRenderer.Render(diagnostic, sink, verbose: true);
        if (diagnostic.At is not { } at)
        {
            return new DiagnosticView(null, 0, 0, 0, 0, diagnostic.Kind, diagnostic.Code, diagnostic.Message, text);
        }

        var place = sink.Resolve(at);
        var (line, column) = place.File.Position(place.Span.Start);
        var (endLine, endColumn) = place.File.Position(place.Span.End);
        return new DiagnosticView(nameOf(place.File.Path), line, column, endLine, endColumn, diagnostic.Kind, diagnostic.Code, diagnostic.Message, text);
    }
}
