using System.Diagnostics;
using System.Globalization;
using System.Text;
using CkLang.Compiler.Driver;

namespace CkLang.CLI;

/// <summary>
/// The table `--verbose` prints after `ckc build` and `ckc run`: where the time of a compile went, phase by phase, in
/// the cold compile and in the same compile run a second time in the same process. The difference of the two columns
/// is what the JIT and the first touch of everything cost. A phase the warm compile did not run shows a dash.
/// </summary>
public static class PhaseReport
{
    /// <summary>The phase of a run that is no part of the compile: the built program running.</summary>
    public const string RunPhase = "run";

    private const string StartupLabel = "process start to Main";
    private const string TotalLabel = "compile total";
    private const string Header = "phase";
    private const string ColdHeader = "cold ms";
    private const string WarmHeader = "warm ms";
    private const string Missing = "-";
    private const string MillisecondsFormat = "F1";
    private const int NameWidth = 24;
    private const int ColumnWidth = 10;

    /// <summary>How long ago the process started, by the process's own start time; the clock is <paramref name="time"/>.</summary>
    public static TimeSpan SinceProcessStart(TimeProvider time)
    {
        using var process = Process.GetCurrentProcess();
        return time.GetUtcNow() - process.StartTime.ToUniversalTime();
    }

    /// <summary>
    /// The table of <paramref name="cold"/> and <paramref name="warm"/>, one line per phase in the order the cold
    /// compile ran them, a phase that ran twice summed. The run, when there was one, follows the compile's total.
    /// </summary>
    public static string Table(TimeSpan startup, IReadOnlyList<PhaseTime> cold, IReadOnlyList<PhaseTime> warm)
    {
        var coldTimes = Summed(cold);
        var warmTimes = Summed(warm);
        var text = new StringBuilder();
        Line(text, Header, ColdHeader, WarmHeader);
        Line(text, StartupLabel, Milliseconds(startup), Missing);
        foreach (var (phase, elapsed) in coldTimes.Where(pair => pair.Key != RunPhase))
        {
            Line(text, phase, Milliseconds(elapsed), Cell(warmTimes, phase));
        }

        Line(text, TotalLabel, Milliseconds(Total(coldTimes)), Milliseconds(Total(warmTimes)));
        if (coldTimes.TryGetValue(RunPhase, out var ran))
        {
            Line(text, RunPhase, Milliseconds(ran), Missing);
        }

        return text.ToString().TrimEnd('\n');
    }

    /// <summary>The time of each phase name, in the order the names first ran; a name that ran twice adds its times.</summary>
    private static Dictionary<string, TimeSpan> Summed(IReadOnlyList<PhaseTime> phases)
    {
        var sums = new Dictionary<string, TimeSpan>();
        foreach (var phase in phases)
        {
            sums.TryGetValue(phase.Phase, out var before);
            sums[phase.Phase] = before + phase.Elapsed;
        }

        return sums;
    }

    private static TimeSpan Total(Dictionary<string, TimeSpan> times)
    {
        var total = TimeSpan.Zero;
        foreach (var (phase, elapsed) in times)
        {
            if (phase != RunPhase)
            {
                total += elapsed;
            }
        }

        return total;
    }

    private static string Cell(Dictionary<string, TimeSpan> times, string phase) =>
        times.TryGetValue(phase, out var elapsed) ? Milliseconds(elapsed) : Missing;

    private static void Line(StringBuilder text, string name, string cold, string warm) =>
        text.Append(name.PadRight(NameWidth)).Append(cold.PadLeft(ColumnWidth)).Append(warm.PadLeft(ColumnWidth)).Append('\n');

    private static string Milliseconds(TimeSpan span) =>
        span.TotalMilliseconds.ToString(MillisecondsFormat, CultureInfo.InvariantCulture);
}
