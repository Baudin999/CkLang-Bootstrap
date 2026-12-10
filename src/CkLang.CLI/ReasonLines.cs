using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// The reasons the diagnostics of a sink rest on, one line each, as a compiler test pins them with a `reason` line,
/// which tests/cktest/README.md defines: `E0795: 10, 5: the test x < 10 at 7:8`, the code and place of the diagnostic,
/// then the reason's words, and for one the source states, `at` its line and column.
/// </summary>
public static class ReasonLines
{
    /// <summary>The start of a line of a compiler test that pins a reason.</summary>
    public const string Prefix = "reason ";

    /// <summary>One line for each reason of each diagnostic <paramref name="sink"/> holds at a place, in source order.</summary>
    public static IReadOnlyList<string> Of(ErrorSink sink)
    {
        var lines = new List<string>();
        foreach (var diagnostic in sink.Diagnostics)
        {
            if (diagnostic.At is not { } at)
            {
                continue;
            }

            var (line, column) = Position(at, sink);
            foreach (var reason in diagnostic.Reasons)
            {
                lines.Add($"{diagnostic.Code}: {line}, {column}: {Words(reason, sink)}");
            }
        }

        return lines;
    }

    private static string Words(DiagnosticReason reason, ErrorSink sink)
    {
        if (reason.At is not { } at)
        {
            return reason.Words;
        }

        var (line, column) = Position(at, sink);
        return $"{reason.Words} at {line}:{column}";
    }

    private static (int Line, int Column) Position(SourceId at, ErrorSink sink)
    {
        var place = sink.Resolve(at);
        return place.File.Position(place.Span.Start);
    }
}
