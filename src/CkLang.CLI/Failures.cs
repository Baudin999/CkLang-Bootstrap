using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// Turns a compile failure into its printed form and an exit status. A verb that stops on what the sink holds answers
/// null, and every diagnostic of the sink prints, in source order. A defect of the compiler in the sink fails the verb
/// whatever it answered, with <see cref="DefectStatus"/>. An error with no place in a source file is thrown as a
/// <see cref="CompilerException"/> or an <see cref="IOException"/>. Anything else the verb throws is a defect, reported
/// into the sink, so no raw exception reaches the user.
/// </summary>
public static class Failures
{
    /// <summary>The status of a verb the compiler hit a defect in, apart from the program's own refusals.</summary>
    public const int DefectStatus = 70;

    /// <summary>Runs the verb; a failure prints to <paramref name="errors"/>, then <paramref name="reported"/> runs, and the status is not 0.</summary>
    public static int Guard(bool verbose, TextWriter errors, ErrorSink sink, Func<int?> action, Action? reported = null)
    {
        int? status;
        try
        {
            status = action();
        }
        catch (Exception error) when (error is CompilerException or IOException)
        {
            errors.WriteLine($"ckc: {error.Message}");
            reported?.Invoke();
            return 1;
        }
        catch (Exception defect)
        {
            sink.Report(defect);
            status = null;
        }

        if (status is { } done && !sink.Defective)
        {
            return done;
        }

        if (!sink.Failed)
        {
            sink.Report(new InvalidOperationException("a verb stopped on what the sink holds, and the sink holds nothing"));
        }

        foreach (var diagnostic in sink.Diagnostics)
        {
            errors.WriteLine(DiagnosticRenderer.Render(diagnostic, sink, verbose));
        }

        reported?.Invoke();
        return sink.Defective ? DefectStatus : 1;
    }
}
