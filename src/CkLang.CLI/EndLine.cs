using System.Buffers.Binary;
using System.Globalization;
using System.Text.RegularExpressions;
using CkLang.Compiler.Emitters.X86;

namespace CkLang.CLI;

/// <summary>
/// The line of a compiler test that says how its program ends, which tests/cktest/README.md defines: it returns from
/// main, and `returns: 78498` states every bit of the Int main returns, its exit code; or it crashes and never returns
/// from main, and `crashes: 101` states the status it exits with: 101 for a raise and 102 for a stack the machine
/// cannot give, the two ways the language ends a program early. The inspector reads main's result from the real
/// running binary, so the line holds of the machine, never of the compiler's account. A program that returns exits
/// with the status the crt gives it, the low 8 bits of that Int, and the line holds that too: one line never means
/// both a value and a crash.
/// </summary>
public sealed partial class EndLine
{
    /// <summary>The start of a line that says the program returns from main.</summary>
    public const string ReturnsPrefix = "returns: ";

    /// <summary>The start of a line that says the program crashes.</summary>
    public const string CrashesPrefix = "crashes: ";

    private const int StatusMask = 0xFF;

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
            if (status is not (X86Emitter.UntrappedRaiseStatus or X86Emitter.NoStackStatus))
            {
                malformed = $"a program crashes only with {X86Emitter.UntrappedRaiseStatus}, a raise, or {X86Emitter.NoStackStatus}, a stack the " +
                    "machine cannot give; any other end is the compiler's defect or the machine failing, which no test states";
                return null;
            }

            return new EndLine(line, returns: false, status);
        }

        malformed = "it is not `returns: <integer>`, as `returns: 78498`, or `crashes: <status>`, as `crashes: 101`";
        return null;
    }

    /// <summary>Why the line does not hold of <paramref name="inspection"/>; null when it holds.</summary>
    public string? Failed(StackInspector.Inspection? inspection)
    {
        if (inspection is null)
        {
            return $"no inspected run answers `{_line}`";
        }

        if (!_returns)
        {
            return inspection.Returned is { } word ? $"the program returns {Value(word.First)} from main, so it does not crash: `{_line}`"
                : inspection.Status != _value ? $"the program crashes with exit {inspection.Status}, not `{_line}`"
                : null;
        }

        if (inspection.Returned is not { } reading)
        {
            return $"the program never returns from main: it exits {inspection.Status}, not `{_line}`";
        }

        if (reading.Bytes(0, sizeof(long)) is not { } bytes)
        {
            return $"the bits of main's result hold no value the program wrote: the two runs read them apart, under two paints: `{_line}`\n{Machine(reading)}";
        }

        var value = Value(bytes);
        if (value != _value)
        {
            return $"main returns {value}, not `{_line}`\n{Machine(reading)}";
        }

        var status = value & StatusMask;
        return inspection.Status != status
            ? $"main returns {value}, and the program exits {inspection.Status}, not {status}, the low 8 bits of its Int, the status the crt gives it: `{_line}`"
            : null;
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
