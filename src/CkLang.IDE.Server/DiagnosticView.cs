using CkLang.Compiler.Foundation;

namespace CkLang.IDE.Server;

/// <summary>
/// A diagnostic of the sink as the page shows it: where it lies, or null for one with no place in a source file, as a
/// linker's; whose fault it is; its code, which the book explains; its terse message and its verbose help; and the
/// reasons it rests on, each where the source states it. The page renders what it carries, as the terminal renders the
/// same diagnostic.
/// </summary>
public sealed record DiagnosticView(PlaceView? At, DiagnosticKind Kind, string Code, string Message, string Help, IReadOnlyList<ReasonView> Reasons)
{
    /// <summary>
    /// <paramref name="diagnostic"/>, which <paramref name="sink"/> holds, each file named as <paramref name="nameOf"/>
    /// names a path.
    /// </summary>
    public static DiagnosticView Of(Diagnostic diagnostic, ErrorSink sink, Func<string, string?> nameOf)
    {
        var reasons = new List<ReasonView>();
        foreach (var reason in diagnostic.Reasons)
        {
            reasons.Add(new ReasonView(Place(reason.At, sink, nameOf), reason.Words));
        }

        return new DiagnosticView(Place(diagnostic.At, sink, nameOf), diagnostic.Kind, diagnostic.Code, diagnostic.Message, diagnostic.Help, reasons);
    }

    private static PlaceView? Place(SourceId? at, ErrorSink sink, Func<string, string?> nameOf)
    {
        if (at is not { } id)
        {
            return null;
        }

        return PlaceView.Of(sink.Resolve(id), nameOf);
    }
}

/// <summary>
/// A place in a source file: the file of the project, by its path in the folder, or null for one outside it, as a
/// stdlib's; the file as `ckc` shows it, which names one outside too; and where it starts and ends, 1-based.
/// </summary>
public sealed record PlaceView(string? File, string Shown, int Line, int Column, int EndLine, int EndColumn)
{
    /// <summary><paramref name="place"/>, its file named as <paramref name="nameOf"/> names a path: by its path in the project's folder, or null outside it.</summary>
    public static PlaceView Of(SourcePlace place, Func<string, string?> nameOf)
    {
        var (line, column) = place.File.Position(place.Span.Start);
        var (endLine, endColumn) = place.File.Position(place.Span.End);
        return new PlaceView(nameOf(place.File.Path), place.File.Shown, line, column, endLine, endColumn);
    }
}

/// <summary>A reason a diagnostic rests on: where the source states it, or null for one no place states, and its words.</summary>
public sealed record ReasonView(PlaceView? At, string Words);
