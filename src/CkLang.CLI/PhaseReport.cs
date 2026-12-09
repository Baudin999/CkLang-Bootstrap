using System.Diagnostics;
using System.Globalization;
using System.Text;
using CkLang.Compiler.Driver;

namespace CkLang.CLI;

/// <summary>
/// Where the time of a verb went. After `ckc build --verbose` and `ckc run --verbose`, a table of the compile, phase by
/// phase, in the cold compile and in the same compile run a second time in the same process. The difference of the two
/// columns is what the JIT and the first touch of everything cost. A phase the warm compile did not run shows a dash.
/// After the items of `ckc test --times` and `ckc batch --times`, lines that each start with <see cref="Prefix"/>, so a
/// reader of the verb's output tells them from every other line.
/// </summary>
public static class PhaseReport
{
    /// <summary>What each line of the report of a verb that runs many items starts with.</summary>
    public const string Prefix = "time  ";

    /// <summary>How many of the slowest items the report of a verb that runs many names.</summary>
    public const int Slowest = 10;

    private const string OutsideLabel = "outside every phase";
    private const string WholeFormat = "F0";
    private const int TimedWidth = 8;

    private const string StartupLabel = "process start to Main";
    private const string TotalLabel = "compile total";
    private const string RunLabel = "run";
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
    /// compile ran them, a phase that ran twice summed. The run, <paramref name="ran"/>, follows the compile's total.
    /// </summary>
    public static string Table(TimeSpan startup, IReadOnlyList<PhaseTime> cold, IReadOnlyList<PhaseTime> warm, TimeSpan? ran)
    {
        var coldTimes = Summed(cold);
        var warmTimes = Summed(warm);
        var text = new StringBuilder();
        Line(text, Header, ColdHeader, WarmHeader);
        Line(text, StartupLabel, Milliseconds(startup), Missing);
        foreach (var (phase, elapsed) in coldTimes)
        {
            Line(text, phase, Milliseconds(elapsed), Cell(warmTimes, phase));
        }

        Line(text, TotalLabel, Milliseconds(Total(coldTimes)), Milliseconds(Total(warmTimes)));
        if (ran is { } ranFor)
        {
            Line(text, RunLabel, Milliseconds(ranFor), Missing);
        }

        return text.ToString().TrimEnd('\n');
    }

    /// <summary>
    /// The report of <paramref name="verb"/>, which ran <paramref name="items"/>, its <paramref name="nouns"/>, on
    /// <paramref name="workers"/> workers at once, from the first to the last in <paramref name="pooled"/>, after the
    /// process took <paramref name="startup"/> to reach Main and its setup took <paramref name="setup"/>: what came
    /// before the first item, then the <see cref="Slowest"/> items, the slowest first.
    /// </summary>
    public static IReadOnlyList<string> Many(string verb, string nouns, TimeSpan startup, TimedItem setup,
        TimeSpan pooled, int workers, IReadOnlyList<TimedItem> items)
    {
        var lines = new List<string>();
        lines.Add($"{Prefix}ckc {verb}, before its {nouns}:");
        lines.Add(Timed(startup, StartupLabel));
        lines.AddRange(Breakdown(setup.Phases, setup.Took, setup.Name));
        lines.Add(string.Create(CultureInfo.InvariantCulture,
            $"{Prefix}ckc {verb}, {items.Count} {nouns} on {workers} workers, {Whole(pooled)} ms from the first to the last;"
            + $" the {Slowest} slowest:"));
        foreach (var item in items.OrderByDescending(item => item.Took).Take(Slowest))
        {
            lines.Add(Timed(item.Took, item.Name));
        }

        return lines;
    }

    /// <summary>
    /// Each phase the clocks of <paramref name="items"/>, the <paramref name="nouns"/> <paramref name="verb"/> ran,
    /// recorded, summed over every item, as <see cref="Breakdown"/> prints it.
    /// </summary>
    public static IReadOnlyList<string> Phases(string verb, string nouns, IReadOnlyList<TimedItem> items)
    {
        var took = TimeSpan.Zero;
        foreach (var item in items)
        {
            took += item.Took;
        }

        var phases = items.SelectMany(item => item.Phases).ToList();
        return [$"{Prefix}ckc {verb}, each phase summed over all {nouns}:", .. Breakdown(phases, took, $"all {nouns}")];
    }

    /// <summary>
    /// Each phase of <paramref name="phases"/>, a name that ran twice summed, the most time first; then the time of
    /// <paramref name="took"/> no phase holds, and <paramref name="took"/> itself, as <paramref name="whole"/>.
    /// </summary>
    private static IEnumerable<string> Breakdown(IReadOnlyList<PhaseTime> phases, TimeSpan took, string whole)
    {
        var sums = Summed(phases);
        foreach (var (phase, elapsed) in sums.OrderByDescending(pair => pair.Value))
        {
            yield return Timed(elapsed, phase);
        }

        yield return Timed(took - Total(sums), OutsideLabel);
        yield return Timed(took, whole);
    }

    /// <summary>
    /// One line of the report of a verb that runs many items: <paramref name="elapsed"/> in whole milliseconds, then
    /// what took it, in the form the gate prints its own steps in.
    /// </summary>
    private static string Timed(TimeSpan elapsed, string label) =>
        Prefix + Whole(elapsed).PadLeft(TimedWidth) + " ms  " + label;

    private static string Whole(TimeSpan span) =>
        span.TotalMilliseconds.ToString(WholeFormat, CultureInfo.InvariantCulture);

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
        foreach (var elapsed in times.Values)
        {
            total += elapsed;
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
