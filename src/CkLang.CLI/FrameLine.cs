using System.Globalization;
using System.Text;
using System.Text.RegularExpressions;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// A `frame` line of a compiler test, which tests/cktest/README.md defines: what a function's frame holds at a pause,
/// as the test's author derives it from the language's rules, as
/// `frame fn main at return: a Tag @0 (10) = u8 @0 3, bytes @1 "abc", i16 @8 39`. It names one local the source
/// declares, by its name and, where two share it, by the line and column of its declaration; its type as the source
/// writes it; its offset from the frame's base, or from the incoming area's; its bytes; and the value of each part, each
/// at its offset in the local and stored as its format says. The line holds when the binary's frame table puts that
/// local where the line says, and the bytes the inspector read there, at the pause, are each part's value. The offsets
/// and the values come from the line, never from the table, so a local the compiler put elsewhere, or laid out otherwise
/// than the rules say, fails the line however sure the table is.
/// </summary>
public sealed partial class FrameLine
{
    /// <summary>What every `frame` line starts with.</summary>
    public const string Prefix = "frame ";

    private const string FunctionMark = "fn ";
    private const string Separator = ", ";
    private const string TextFormat = "bytes";
    private const int BitsPerByte = 8;
    private static readonly IReadOnlyDictionary<string, StackInspector.Point> Points = new Dictionary<string, StackInspector.Point>(StringComparer.Ordinal)
    {
        [" at entry: "] = StackInspector.Point.Entry,
        [" at return: "] = StackInspector.Point.Return,
    };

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

    /// <summary>
    /// One part of the local: <see cref="Width"/> bytes at <see cref="Offset"/> in it, an integer of
    /// <see cref="Format"/> little-endian, or, when <see cref="Text"/> is given, the bytes of that text.
    /// </summary>
    private sealed record Part(long Offset, IntegerFormat? Format, Int128 Value, string? Text)
    {
        public int Width => Text is { } text ? text.Length : Format!.Value.Bits / BitsPerByte;

        public string Spelled => Text is { } text ? $"{TextFormat} @{Number(Offset)} \"{text}\"" : $"{Name(Format!.Value)} @{Number(Offset)} {Value}";

        /// <summary>Whether <paramref name="bytes"/>, the part's width of them, hold the part's value.</summary>
        public bool Holds(byte[] bytes) => Text is { } text ? bytes.SequenceEqual(Encoding.ASCII.GetBytes(text)) : Decoded(bytes) == Value;

        /// <summary>The integer <paramref name="bytes"/> hold, little-endian, its sign extended when the format is signed.</summary>
        public Int128 Decoded(byte[] bytes)
        {
            UInt128 value = 0;
            for (var index = bytes.Length - 1; index >= 0; index--)
            {
                value = (value << BitsPerByte) | bytes[index];
            }

            var bits = bytes.Length * BitsPerByte;
            return Format!.Value.Signed && (value >> (bits - 1)) == 1 ? (Int128)value - (Int128.One << bits) : (Int128)value;
        }
    }

    /// <summary>The line <paramref name="line"/>, or null with <paramref name="malformed"/> saying why it is none.</summary>
    public static FrameLine? Parse(string line, out string? malformed)
    {
        malformed = null;
        var body = line[Prefix.Length..];
        var (mark, point) = Points.Select(each => (each.Key, each.Value)).Where(each => body.Contains(each.Key, StringComparison.Ordinal))
            .OrderBy(each => body.IndexOf(each.Key, StringComparison.Ordinal)).FirstOrDefault();
        if (mark is null || !body.StartsWith(FunctionMark, StringComparison.Ordinal))
        {
            malformed = "it names no `fn <label> at entry:` or `fn <label> at return:`";
            return null;
        }

        var at = body.IndexOf(mark, StringComparison.Ordinal);
        var function = body[FunctionMark.Length..at];
        var rest = body[(at + mark.Length)..];
        var equals = rest.IndexOf(" = ", StringComparison.Ordinal);
        if (equals < 0 || Head().Match(rest[..equals]) is not { Success: true } head)
        {
            malformed = "its local is not `<name> [<line>:<column>] <type> [incoming ]@<offset> (<bytes>) = <parts>`";
            return null;
        }

        var parts = Parts(rest[(equals + 3)..]);
        if (parts is null)
        {
            malformed = "its parts are not `<format> @<offset> <integer>` or `bytes @<offset> \"<text>\"`, one after another, apart by `, `";
            return null;
        }

        var bytes = long.Parse(head.Groups["bytes"].Value, CultureInfo.InvariantCulture);
        if (parts.FirstOrDefault(part => part.Offset + part.Width > bytes) is { } past)
        {
            malformed = $"its part `{past.Spelled}` lies past the local's {Number(bytes)} bytes";
            return null;
        }

        if (parts.FirstOrDefault(part => part.Format is { } format && (part.Value < format.Min || part.Value > format.Max)) is { } outside)
        {
            malformed = $"its part `{outside.Spelled}` holds a value its format does not";
            return null;
        }

        (int, int)? declared = head.Groups["line"].Success
            ? (int.Parse(head.Groups["line"].Value, CultureInfo.InvariantCulture), int.Parse(head.Groups["column"].Value, CultureInfo.InvariantCulture))
            : null;
        return new FrameLine(line, new StackInspector.Pause(function, point), head.Groups["name"].Value, declared, head.Groups["type"].Value,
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
            return $"the run never reaches `{label}` at {Pause.At.ToString().ToLowerInvariant()}, so it reads nothing for `{_line}`";
        }

        if (frame.Homes.FirstOrDefault(home => !sink.Map.Holds(home.Local)) is { } stray)
        {
            var defect = $"the frame table of `{label}` names a local by the source id {Number(stray.Local.Index)}, which the compile that built it does not hold";
            sink.Report(new InvalidOperationException(defect), null);
            return $"{defect}: `{_line}`";
        }

        var homes = frame.Homes.Select(home => (Home: home, Declared: Declaration(home, sink))).ToList();
        var named = homes.Where(home => home.Declared.Name == _name && (_declared is null || _declared == home.Declared.At)).ToList();
        var held = string.Join(Separator, homes.Select(home => $"{home.Declared.Name} {Place(home.Declared.At)} {home.Home.Type} {Where(home.Home.Offset, frame)}"));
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
            : found.Offset != offset ? $"the compiler puts `{_name}` at {Where(found.Offset, frame)} of the frame, not {Where(offset, frame)}"
            : found.Bytes != _bytes ? $"the compiler gives `{_name}` {Number(found.Bytes)} bytes, not {Number(_bytes)}"
            : null;
        if (wrong is not null)
        {
            return $"{wrong}: `{_line}`";
        }

        foreach (var part in _parts)
        {
            if (reading.Bytes(offset + part.Offset, part.Width) is not { } bytes)
            {
                return $"at `{label}` at {Pause.At.ToString().ToLowerInvariant()}, the bytes of `{part.Spelled}` hold no value the program wrote: the two runs read them apart, under two paints\n" +
                    Dump(reading, offset);
            }

            if (!part.Holds(bytes))
            {
                var holds = part.Text is null ? part.Decoded(bytes).ToString(CultureInfo.InvariantCulture) : $"\"{Printed(bytes)}\"";
                return $"at `{label}` at {Pause.At.ToString().ToLowerInvariant()}, `{_name}` holds {holds} where `{part.Spelled}` says\n" + Dump(reading, offset);
            }
        }

        return null;
    }

    /// <summary>The name a home's local declares and the line and column of that declaration, as <paramref name="sink"/> resolves its source id.</summary>
    private static (string Name, (int Line, int Column) At) Declaration(BinaryFrames.Home home, ErrorSink sink)
    {
        var place = sink.Resolve(home.Local);
        return (place.Text, place.File.Position(place.Span.Start));
    }

    /// <summary>The bytes of the local from <paramref name="offset"/>, as the first run read them, in hex.</summary>
    private string Dump(StackInspector.Reading reading, long offset) =>
        $"the machine holds `{_name}` as {string.Join(' ', reading.First.Skip((int)offset).Take((int)_bytes).Select(value => value.ToString("x2", CultureInfo.InvariantCulture)))}";

    private string Spelled() => _declared is { } at ? $"{_name} {Place(at)}" : _name;

    /// <summary>Where a home lies, as a line spells it: `@8` in the frame, or `incoming @0` past it.</summary>
    private static string Where(long offset, BinaryFrames.Function frame) =>
        offset >= frame.StackBytes ? $"incoming @{Number(offset - frame.StackBytes)}" : $"@{Number(offset)}";

    private static string Place((int Line, int Column) at) => $"{Number(at.Line)}:{Number(at.Column)}";

    private static string Printed(byte[] bytes) => string.Concat(bytes.Select(value => value is >= 0x20 and < 0x7F ? ((char)value).ToString() : $"\\x{value:x2}"));

    private static string Name(IntegerFormat format) => $"{(format.Signed ? 'i' : 'u')}{Number(format.Bits)}";

    private static string Number(long value) => value.ToString(CultureInfo.InvariantCulture);

    /// <summary>The parts of <paramref name="text"/> in order, or null when it is not one part after another.</summary>
    private static List<Part>? Parts(string text)
    {
        var parts = new List<Part>();
        var at = 0;
        while (at < text.Length)
        {
            if (parts.Count > 0)
            {
                if (!text[at..].StartsWith(Separator, StringComparison.Ordinal))
                {
                    return null;
                }

                at += Separator.Length;
            }

            var match = PartPattern().Match(text, at);
            if (!match.Success || match.Index != at)
            {
                return null;
            }

            var offset = long.Parse(match.Groups["offset"].Value, CultureInfo.InvariantCulture);
            parts.Add(match.Groups["text"].Success
                ? new Part(offset, null, 0, match.Groups["text"].Value)
                : new Part(offset, new IntegerFormat(int.Parse(match.Groups["bits"].Value, CultureInfo.InvariantCulture), match.Groups["sign"].Value == "i"),
                    Int128.Parse(match.Groups["value"].Value, CultureInfo.InvariantCulture), null));
            at += match.Length;
        }

        return parts.Count == 0 ? null : parts;
    }

    [GeneratedRegex(@"^(?<name>\S+)(?: (?<line>\d+):(?<column>\d+))? (?<type>.+?) (?<incoming>incoming )?@(?<offset>\d+) \((?<bytes>\d+)\)$")]
    private static partial Regex Head();

    [GeneratedRegex("(?:(?<sign>[iu])(?<bits>8|16|32|64) @(?<offset>\\d+) (?<value>-?\\d+)|bytes @(?<offset>\\d+) \"(?<text>[ -!#-~]*)\")")]
    private static partial Regex PartPattern();
}
