using System.Globalization;
using System.Text.RegularExpressions;
using static CkLang.CLI.ValueParts;

namespace CkLang.CLI;

/// <summary>
/// A `state` line of a compiler test, which tests/cktest/README.md defines: what a state's static object holds at a
/// pause, as the test's author derives it from the language's rules, as
/// `state Counter (128) at return of fn main: i64 @0 5, u8 @8 1, bits @16 11111`, or at `exit` for a state the run ends
/// with, which a run that crashes leaves as it was. It names the state, an actor's or a
/// mock's as `Book::mock`; the bytes its object takes, whole cache lines; the pause; and the value of each part, each at
/// its offset in the object, written as a `frame` line writes its parts. The line holds when the binary's table of
/// states puts that state at that size, and the bytes the inspector read from it at the pause are each part's value. A
/// byte of the object the run had yet to write holds no value, so a part that reads one fails the line. The sizes, the
/// offsets and the values come from the line, never from the table.
/// </summary>
public sealed partial class StateLine
{
    /// <summary>What every `state` line starts with.</summary>
    public const string Prefix = "state ";

    private readonly string _line;
    private readonly string _name;
    private readonly long _bytes;
    private readonly IReadOnlyList<Part> _parts;

    private StateLine(string line, StackInspector.Pause pause, string name, long bytes, IReadOnlyList<Part> parts)
    {
        _line = line;
        Pause = pause;
        _name = name;
        _bytes = bytes;
        _parts = parts;
    }

    /// <summary>The pause the line reads at.</summary>
    public StackInspector.Pause Pause { get; }

    /// <summary>The line <paramref name="line"/>, or null with <paramref name="malformed"/> saying why it is none.</summary>
    public static StateLine? Parse(string line, out string? malformed)
    {
        malformed = null;
        if (State().Match(line) is not { Success: true } state)
        {
            malformed = "it is not `state <name> (<bytes>) at entry of fn <label>: <parts>`, `state <name> (<bytes>) at return of fn <label>: <parts>` or `state <name> (<bytes>) at exit: <parts>`";
            return null;
        }

        var bytes = long.Parse(state.Groups["bytes"].Value, CultureInfo.InvariantCulture);
        var parts = Within(state.Groups["parts"].Value, bytes, "the state", out malformed);
        if (parts is null)
        {
            return null;
        }

        var name = state.Groups["name"].Value;
        if (!state.Groups["point"].Success)
        {
            return new StateLine(line, StackInspector.Pause.Exiting(name), name, bytes, parts);
        }

        return new StateLine(line, StackInspector.Pause.Of(state.Groups["point"].Value, state.Groups["function"].Value, name), name, bytes, parts);
    }

    /// <summary>Why the line does not hold of <paramref name="inspection"/>; null when it holds.</summary>
    public string? Failed(StackInspector.Inspection? inspection)
    {
        if (inspection is null)
        {
            return $"no inspected run answers `{_line}`";
        }

        if (inspection.States.FirstOrDefault(held => held.Name == _name) is not { } found)
        {
            var held = string.Join(Separator, inspection.States.Select(state => state.Name));
            return $"the binary's table of states holds no `{_name}`; it holds {(held.Length == 0 ? "none" : held)}: `{_line}`";
        }

        if (found.Bytes != _bytes)
        {
            return $"the compiler gives `{_name}` {Number(found.Bytes)} bytes, not {Number(_bytes)}: `{_line}`";
        }

        if (!inspection.Paused.TryGetValue(Pause, out var reading))
        {
            return StackInspector.Inspection.Unreached(Pause, _line);
        }

        return Disagreement(_parts, reading, 0, _bytes, $"at {Pause.Spelled}", $"`{_name}`");
    }

    [GeneratedRegex(@"^state (?<name>\S+) \((?<bytes>\d+)\) at (?:exit|(?<point>entry|return) of fn (?<function>.+?)): (?<parts>.+)$")]
    private static partial Regex State();
}
