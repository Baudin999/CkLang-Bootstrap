using System.Globalization;
using System.Text;

namespace CkLang.Compiler.Foundation;

/// <summary>
/// Renders a diagnostic. The terse form is one line a tool can read. The verbose form adds the source line, a caret
/// under the span, and the help text, in the manner of Elm.
/// </summary>
public static class DiagnosticRenderer
{
    private const string Error = "error";
    private const string Compiler = "compiler";
    private const string Warning = "warning";
    private const char Caret = '^';
    private const char Blank = ' ';

    /// <summary>
    /// <paramref name="diagnostic"/>, its place resolved by <paramref name="sink"/>. A defect of the compiler reads
    /// `compiler` where a refusal reads `error`, and its help is its stack trace; a warning reads `warning`. One with
    /// no place in a source file reads `ckc:`, and a defect `ckc: compiler:`.
    /// </summary>
    public static string Render(Diagnostic diagnostic, ErrorSink sink, bool verbose)
    {
        var kind = diagnostic.Kind switch
        {
            DiagnosticKind.Compiler => Compiler,
            DiagnosticKind.Warning => Warning,
            _ => Error,
        };
        var head = diagnostic.Code is null ? kind : $"{kind}[{diagnostic.Code}]";
        if (diagnostic.At is not { } at)
        {
            var placeless = diagnostic.Kind == DiagnosticKind.Compiler ? $"ckc: {head}: {diagnostic.Message}" : $"ckc: {diagnostic.Message}";
            return verbose && diagnostic.Help.Length > 0 ? $"{placeless}\n\n{diagnostic.Help}" : placeless;
        }

        var place = sink.Resolve(at);
        var (line, column) = place.File.Position(place.Span.Start);
        var terse = $"{place.File.Shown}:{line}:{column}: {head}: {diagnostic.Message}";
        return verbose ? Explain(diagnostic, place, terse, line, column) : terse;
    }

    private static string Explain(Diagnostic diagnostic, SourcePlace place, string terse, int line, int column)
    {
        var text = place.File.Line(line);
        var gutter = line.ToString(CultureInfo.InvariantCulture);
        var width = Math.Max(1, Math.Min(place.Span.Length, text.Length - column + 1));
        var margin = new string(Blank, gutter.Length);
        var caret = $"{new string(Blank, column - 1)}{new string(Caret, width)}";
        return new StringBuilder()
            .AppendLine(terse)
            .AppendLine()
            .AppendLine($"{gutter} | {text}")
            .AppendLine($"{margin} | {caret}")
            .AppendLine()
            .Append(diagnostic.Help)
            .ToString();
    }
}
