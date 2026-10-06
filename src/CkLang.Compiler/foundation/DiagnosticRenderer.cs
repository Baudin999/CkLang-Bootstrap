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
    private const char Caret = '^';
    private const char Blank = ' ';

    public static string Render(Diagnostic diagnostic, bool verbose)
    {
        var (line, column) = diagnostic.Source.Position(diagnostic.Span.Start);
        var head = diagnostic.Code is null ? Error : $"{Error}[{diagnostic.Code}]";
        var terse = $"{diagnostic.Source.Path}:{line}:{column}: {head}: {diagnostic.Message}";
        return verbose ? Explain(diagnostic, terse, line, column) : terse;
    }

    private static string Explain(Diagnostic diagnostic, string terse, int line, int column)
    {
        var text = diagnostic.Source.Line(line);
        var gutter = line.ToString(CultureInfo.InvariantCulture);
        var width = Math.Max(1, Math.Min(diagnostic.Span.Length, text.Length - column + 1));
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
