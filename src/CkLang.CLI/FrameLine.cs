using System.Globalization;
using System.Text.RegularExpressions;
using CkLang.Compiler.Foundation;
using static CkLang.CLI.ValueParts;

namespace CkLang.CLI;

/// <summary>
/// A `frame` line of a compiler test, which tests/cktest/README.md defines: what a function's frame holds at a pause,
/// as the test's author derives it from the language's rules, as
/// `frame fn main at return: a Tag @0 (10) = u8 @0 3, bytes @1 "abc", i16 @8 39`. It names one local the source
/// declares, by its name and, where two share it, by the line and column of its declaration; its type as the source
/// writes it; its offset from the frame's base, or from the incoming area's; its bytes; and the value of each part,
/// each at its offset in the local and stored as its format says: an integer, a float compared bit for bit, or a run
/// of bytes. The line holds when the binary's frame table puts
/// that local where the line says, and the bytes the inspector read there, at the pause, are each part's value. The
/// offsets and the values come from the line, never from the table, so a local the compiler put elsewhere, or laid out
/// otherwise than the rules say, fails the line however sure the table is.
/// </summary>
public sealed partial class FrameLine
{
    /// <summary>What every `frame` line starts with.</summary>
    public const string Prefix = "frame ";

    private const string FunctionMark = "fn ";

    private readonly string _line;
    private readonly string _name;
    private readonly (int Line, int Column)? _declared;
    private readonly string _type;
    private readonly bool _incoming;
    private readonly long _offset;
    private readonly long _bytes;
    private readonly IReadOnlyList<Part> _parts;

    private FrameLine(string line, StackInspector.Pause pause, string name, (int, int)? declared, string type, bool incoming, long offset, long bytes,
        IReadOnlyList<Part> parts)
    {
        _line = line;
        Pause = pause;
        _name = name;
        _declared = declared;
        _type = type;
        _incoming = incoming;
        _offset = offset;
        _bytes = bytes;
        _parts = parts;
    }

    /// <summary>The pause the line reads at.</summary>
    public StackInspector.Pause Pause { get; }

    /// <summary>The line <paramref name="line"/>, or null with <paramref name="malformed"/> saying why it is none.</summary>
    public static FrameLine? Parse(string line, out string? malformed)
    {
        malformed = null;
        if (Frame().Match(line) is not { Success: true } frame)
        {
            malformed = "it is not `frame fn <label> at entry: <local> = <parts>` or `frame fn <label> at return: <local> = <parts>`";
            return null;
        }

        if (Head().Match(frame.Groups["head"].Value) is not { Success: true } head)
        {
            malformed = "its local is not `<name> [<line>:<column>] <type> [incoming ]@<offset> (<bytes>)`";
            return null;
        }

        var bytes = long.Parse(head.Groups["bytes"].Value, CultureInfo.InvariantCulture);
        var parts = Within(frame.Groups["parts"].Value, bytes, "the local", out malformed);
        if (parts is null)
        {
            return null;
        }

        (int, int)? declared = head.Groups["line"].Success
            ? (int.Parse(head.Groups["line"].Value, CultureInfo.InvariantCulture), int.Parse(head.Groups["column"].Value, CultureInfo.InvariantCulture))
            : null;
        return new FrameLine(line, StackInspector.Pause.Of(frame.Groups["point"].Value, frame.Groups["function"].Value), head.Groups["name"].Value, declared, head.Groups["type"].Value,
            head.Groups["incoming"].Success, long.Parse(head.Groups["offset"].Value, CultureInfo.InvariantCulture), bytes, parts);
    }

    /// <summary>Why the line does not hold of <paramref name="inspection"/>, each local's source id resolved through <paramref name="sink"/>; null when it holds.</summary>
    public string? Failed(StackInspector.Inspection? inspection, ErrorSink sink)
    {
        if (inspection is null)
        {
            return $"no inspected run answers `{_line}`";
        }

        var label = FunctionMark + Pause.Function;
        if (inspection.Frames.FirstOrDefault(frame => frame.Label == Pause.Function) is not { } frame)
        {
            return $"the binary's frame table holds no `{label}`, so no run pauses in it: `{_line}`";
        }

        if (!inspection.Paused.TryGetValue(Pause, out var reading))
        {
            return StackInspector.Inspection.Unreached(Pause, _line);
        }

        if (frame.Homes.FirstOrDefault(home => !sink.Map.Holds(home.Local)) is { } stray)
        {
            var defect = $"the frame table of `{label}` names a local by the source id {Number(stray.Local.Index)}, which the compile that built it does not hold";
            sink.Report(new InvalidOperationException(defect), null);
            return $"{defect}: `{_line}`";
        }

        var homes = frame.Homes.Select(home => (Home: home, Declared: Declaration(home, sink))).ToList();
        var named = homes.Where(home => home.Declared.Name == _name && (_declared is null || _declared == home.Declared.At)).ToList();
        var held = string.Join(Separator, homes.Select(home => $"{home.Declared.Name} {Place(home.Declared.At)} {home.Home.Type} {Home(home.Home.Offset, frame)}"));
        if (named.Count == 0)
        {
            return $"`{label}` keeps no local `{Spelled()}` in memory; its frame table holds {(held.Length == 0 ? "none" : held)}: `{_line}`";
        }

        if (named.Count > 1)
        {
            return $"`{label}` keeps {named.Count} locals `{_name}` in memory, declared at {string.Join(Separator, named.Select(home => Place(home.Declared.At)))}: name one by its line and column: `{_line}`";
        }

        var (found, _) = named[0];
        var offset = _incoming ? frame.StackBytes + _offset : _offset;
        var wrong = found.Type != _type ? $"the compiler keeps `{_name}` as `{found.Type}`, not `{_type}`"
            : found.Offset != offset ? $"the compiler puts `{_name}` at {Home(found.Offset, frame)} of the frame, not {Home(offset, frame)}"
            : found.Bytes != _bytes ? $"the compiler gives `{_name}` {Number(found.Bytes)} bytes, not {Number(_bytes)}"
            : null;
        if (wrong is not null)
        {
            return $"{wrong}: `{_line}`";
        }

        return Disagreement(_parts, reading, offset, _bytes, $"at {Pause.Spelled}", $"`{_name}`");
    }

    /// <summary>The name a home's local declares and the line and column of that declaration, as <paramref name="sink"/> resolves its source id.</summary>
    private static (string Name, (int Line, int Column) At) Declaration(BinaryFrames.Home home, ErrorSink sink)
    {
        var place = sink.Resolve(home.Local);
        return (place.Text, place.File.Position(place.Span.Start));
    }

    private string Spelled() => _declared is { } at ? $"{_name} {Place(at)}" : _name;

    /// <summary>Where a home lies, as a line spells it: `@8` in the frame, or `incoming @0` past it.</summary>
    private static string Home(long offset, BinaryFrames.Function frame) =>
        offset >= frame.StackBytes ? $"incoming @{Number(offset - frame.StackBytes)}" : $"@{Number(offset)}";

    private static string Place((int Line, int Column) at) => $"{Number(at.Line)}:{Number(at.Column)}";

    [GeneratedRegex(@"^frame fn (?<function>.+?) at (?<point>entry|return): (?<head>.+?) = (?<parts>.+)$")]
    private static partial Regex Frame();

    [GeneratedRegex(@"^(?<name>\S+)(?: (?<line>\d+):(?<column>\d+))? (?<type>.+?) (?<incoming>incoming )?@(?<offset>\d+) \((?<bytes>\d+)\)$")]
    private static partial Regex Head();
}
