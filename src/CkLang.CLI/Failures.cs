using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>Turns a compile failure into its printed form and an exit status. Anything else is a defect and crashes.</summary>
public static class Failures
{
    private static bool IsReported(Exception error) => error is DiagnosticException or CompilerException or IOException;

    /// <summary>Runs the verb; a reported failure prints, then <paramref name="reported"/> runs, and the status is 1.</summary>
    public static int Guard(Options options, Func<int> action, Action? reported = null)
    {
        try
        {
            return action();
        }
        catch (Exception error) when (IsReported(error))
        {
            Console.Error.WriteLine(Describe(error, options.Verbose));
            reported?.Invoke();
            return 1;
        }
    }

    private static string Describe(Exception error, bool verbose) => error is DiagnosticException diagnostic
        ? DiagnosticRenderer.Render(diagnostic.Diagnostic, verbose)
        : $"ckc: {error.Message}";
}
