using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// Turns a compile failure into its printed form and an exit status. A verb that stops on what the sink holds answers
/// null, and every diagnostic of the sink prints, in source order. A verb that answers prints the sink's warnings,
/// which fail nothing, and keeps its status. A defect of the compiler in the sink fails the verb whatever it answered,
/// with <see cref="DefectStatus"/>. A file the CLI itself fails to read, a compiler test, is an error with no place in
/// a source file, and anything else the CLI throws is a defect with no place: both are reported into the sink, so no
/// raw exception reaches the user.
/// </summary>
public static class Failures
{
    /// <summary>The status of a verb the compiler hit a defect in, apart from the program's own refusals.</summary>
    public const int DefectStatus = 70;

    /// <summary>
    /// Runs the verb; a failure prints to <paramref name="errors"/>, and the status is not 0. A verb that answers
    /// prints only the warnings there.
    /// </summary>
    public static int Guard(bool verbose, TextWriter errors, ErrorSink sink, Func<int?> action)
    {
        int? status;
        try
        {
            status = action();
        }
        catch (IOException failed)
        {
            sink.Report(failed.Message, ErrorCodes.Unreadable);
            status = null;
        }
        catch (Exception defect)
        {
            sink.Report(defect, null);
            status = null;
        }

        if (status is { } done && !sink.Defective)
        {
            Print(verbose, errors, sink, diagnostic => diagnostic.Kind == DiagnosticKind.Warning);
            return done;
        }

        if (!sink.Failed)
        {
            sink.Report(new InvalidOperationException("a verb stopped on what the sink holds, and the sink holds nothing"), null);
        }

        Print(verbose, errors, sink, _ => true);
        return sink.Defective ? DefectStatus : 1;
    }

    /// <summary>Prints each diagnostic of <paramref name="sink"/> that <paramref name="shown"/> holds of to <paramref name="errors"/>, in source order.</summary>
    public static void Print(bool verbose, TextWriter errors, ErrorSink sink, Func<Diagnostic, bool> shown)
    {
        foreach (var diagnostic in sink.Diagnostics.Where(shown))
        {
            errors.WriteLine(DiagnosticRenderer.Render(diagnostic, sink, verbose));
        }
    }
}
