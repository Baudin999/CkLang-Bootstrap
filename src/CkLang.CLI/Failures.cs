using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>Turns a compile failure into its printed form and an exit status. Anything else is a defect and crashes.</summary>
public static class Failures
{
    /// <summary>A compile failure, or several thrown at once of which each is one.</summary>
    private static bool IsReported(Exception error) => error is DiagnosticException or CompilerException or IOException
        || (error is AggregateException several && several.InnerExceptions.All(IsReported));

    /// <summary>Runs the verb; a reported failure prints, then <paramref name="reported"/> runs, and the status is 1.</summary>
    public static int Guard(Options options, Func<int> action, Action? reported = null) =>
        Guard(options.Verbose, Console.Error, action, reported);

    /// <summary>As above, the failure printed to <paramref name="errors"/>.</summary>
    public static int Guard(bool verbose, TextWriter errors, Func<int> action, Action? reported = null)
    {
        try
        {
            return action();
        }
        catch (Exception error) when (IsReported(error))
        {
            errors.WriteLine(Describe(error, verbose));
            reported?.Invoke();
            return 1;
        }
    }

    private static string Describe(Exception error, bool verbose) => error switch
    {
        AggregateException several => string.Join('\n', several.InnerExceptions.Select(each => Describe(each, verbose))),
        DiagnosticException diagnostic => DiagnosticRenderer.Render(diagnostic.Diagnostic, verbose),
        _ => $"ckc: {error.Message}",
    };
}
