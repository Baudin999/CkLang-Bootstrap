using System.Buffers.Binary;
using System.Globalization;
using System.Text.RegularExpressions;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// The line of a compiler test that says how the run of its test ends, which tests/cktest/README.md defines: main
/// returns to the test, and `returns: 78498` states every bit of the Int main returns; or the run crashes, in main or
/// in the test after main returns, and `crashes: 101` states the status it exits with: 101 for a raise or a failed
/// assert and 102 for a stack the machine cannot give, the ways the language ends a run early. The inspector reads
/// main's result from the real running binary, so the line holds of the machine, never of the compiler's account. A run
/// in which main returns goes on in the test, which returns and exits 0, and the line holds that too; a run started at
/// main, in a test with no `test fn`, exits with the low 8 bits of what main returns. One line never means both a value
/// and a crash.
/// </summary>
public sealed partial class EndLine
{
    /// <summary>The start of a line that says the program returns from main.</summary>
    public const string ReturnsPrefix = "returns: ";

    /// <summary>The start of a line that says the program crashes.</summary>
    public const string CrashesPrefix = "crashes: ";

    /// <summary>The status of a run whose test returned.</summary>
    private const int Passed = 0;

    /// <summary>The bits of a process's exit status Linux keeps.</summary>
    private const long StatusMask = 0xFF;

    private readonly string _line;
    private readonly bool _returns;
    private readonly long _value;

    private EndLine(string line, bool returns, long value)
    {
        _line = line;
        _returns = returns;
        _value = value;
    }

    /// <summary>Whether <paramref name="line"/> says how the program ends.</summary>
    public static bool Is(string line) =>
        line.StartsWith(ReturnsPrefix, StringComparison.Ordinal) || line.StartsWith(CrashesPrefix, StringComparison.Ordinal);

    /// <summary>The line <paramref name="line"/>, or null with <paramref name="malformed"/> saying why it is none.</summary>
    public static EndLine? Parse(string line, out string? malformed)
    {
        malformed = null;
        if (Returns().Match(line) is { Success: true } returns)
        {
            var value = Int128.Parse(returns.Groups["value"].Value, CultureInfo.InvariantCulture);
            if (value < long.MinValue || value > long.MaxValue)
            {
                malformed = $"main returns an Int, which holds no {value}";
                return null;
            }

            return new EndLine(line, returns: true, (long)value);
        }

        if (Crashes().Match(line) is { Success: true } crashes)
        {
            var status = int.Parse(crashes.Groups["status"].Value, CultureInfo.InvariantCulture);
            if (status is not (ExitStatus.UntrappedRaise or ExitStatus.NoStack))
            {
                malformed = $"a program crashes only with {ExitStatus.UntrappedRaise}, a raise, or {ExitStatus.NoStack}, a stack the " +
                    "machine cannot give; any other end is the compiler's defect or the machine failing, which no test states";
                return null;
            }

            return new EndLine(line, returns: false, status);
        }

        malformed = "it is not `returns: <integer>`, as `returns: 78498`, or `crashes: <status>`, as `crashes: 101`";
        return null;
    }

    /// <summary>
    /// Why the line does not hold of <paramref name="inspection"/>, a run started at a `test fn` when
    /// <paramref name="tested"/> holds, else at main; null when it holds.
    /// </summary>
    public string? Failed(StackInspector.Inspection? inspection, bool tested)
    {
        if (inspection is null)
        {
            return $"no inspected run answers `{_line}`";
        }

        if (!_returns)
        {
            if (inspection.Status != _value)
            {
                return $"the run crashes with exit {inspection.Status}, not `{_line}`";
            }

            return null;
        }

        if (inspection.Returned is not { } reading)
        {
            return $"main never returns to the test: the run exits {inspection.Status}, not `{_line}`";
        }

        if (reading.Bytes(0, Word.Bytes) is not { } bytes)
        {
            return $"the bits of main's result hold no value the program wrote: the two runs read them apart, under two paints: `{_line}`\n{Machine(reading)}";
        }

        var value = Value(bytes);
        if (value != _value)
        {
            return $"main returns {value}, not `{_line}`\n{Machine(reading)}";
        }

        if (!tested)
        {
            return Exited(inspection.Status, value);
        }

        if (inspection.Status != Passed)
        {
            return $"main returns {value}, and the run exits {inspection.Status}, not {Passed}: the test does not return: `{_line}`";
        }

        return null;
    }

    /// <summary>
    /// Why a run started at main, which returned <paramref name="value"/>, does not exit with it: the process exits with
    /// the low 8 bits of the Int main returns, as Linux keeps them of the status; null when it does.
    /// </summary>
    private string? Exited(int status, long value)
    {
        var low = (int)(value & StatusMask);
        if (status != low)
        {
            return $"main returns {value}, and the run exits {status}, not {low}: `{_line}`";
        }

        return null;
    }

    /// <summary>The Int the 8 bytes of %rax hold, little-endian.</summary>
    private static long Value(byte[] word) => BinaryPrimitives.ReadInt64LittleEndian(word);

    private static string Machine(StackInspector.Reading reading) =>
        $"the machine holds %rax as {string.Join(' ', reading.First.Select(value => value.ToString("x2", CultureInfo.InvariantCulture)))}";

    [GeneratedRegex(@"^returns: (?<value>-?\d+)$")]
    private static partial Regex Returns();

    [GeneratedRegex(@"^crashes: (?<status>\d{1,9})$")]
    private static partial Regex Crashes();
}
