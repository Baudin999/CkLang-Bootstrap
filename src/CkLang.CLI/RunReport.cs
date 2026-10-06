using CkLang.Compiler.Emitters.X86;

namespace CkLang.CLI;

/// <summary>
/// The one line `ckc run` prints to stderr after the program: build time, run duration, exit status, and the error if
/// there is one, and for a `.cktest` file its setup and teardown time. Build time spans reading the sources to the
/// linked binary; run duration spans process start to exit.
/// </summary>
public static class RunReport
{
    private const string MillisecondsFormat = "F0";
    private const string RaisedNote = ", untrapped raise";

    public static string Ran(TimeSpan built, TimeSpan ran, int status) =>
        $"ckc run: build {Milliseconds(built)} ms, run {Milliseconds(ran)} ms, exit {status}{Raised(status)}";

    public static string BuildFailed(TimeSpan built) =>
        $"ckc run: build failed after {Milliseconds(built)} ms, not run";

    public static string NotStarted(TimeSpan built) =>
        $"ckc run: build {Milliseconds(built)} ms, the program did not start";

    /// <summary>A report of a `.cktest` run gains its setup, the split into pages, and its teardown, the cleanup.</summary>
    public static string Framed(string report, TimeSpan setup, TimeSpan teardown) =>
        $"{report}, setup {Milliseconds(setup)} ms, teardown {Milliseconds(teardown)} ms";

    /// <summary>A program whose entry itself answers 101 reads the same: the status alone cannot tell them apart.</summary>
    private static string Raised(int status) =>
        status == X86Emitter.UntrappedRaiseStatus ? RaisedNote : string.Empty;

    private static string Milliseconds(TimeSpan span) =>
        span.TotalMilliseconds.ToString(MillisecondsFormat, System.Globalization.CultureInfo.InvariantCulture);
}
