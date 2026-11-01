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
    private const string Separator = ", ";
    private const string TextFormat = "bytes";
    private const string BitsFormat = "bits";
    private const char SetBit = '1';
    private const char ClearBit = '0';
    private const string FloatMark = "f";
    private const string EntryPoint = "entry";
    private const int BitsPerByte = 8;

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

    /// <summary>One part of the local: <see cref="Width"/> bytes at <see cref="Offset"/> in it, and the value they hold.</summary>
    private abstract record Part(long Offset)
    {
        public abstract int Width { get; }

        /// <summary>The part as a line spells it.</summary>
        public abstract string Spelled { get; }

        /// <summary>Why the part is no part of a well-formed line, or null when it is one.</summary>
        public virtual string? Malformed => null;

        /// <summary>Whether <paramref name="bytes"/>, the part's width of them, hold the part's value.</summary>
        public abstract bool Holds(byte[] bytes);

        /// <summary>The value <paramref name="bytes"/> hold, as the part's format spells it.</summary>
        public abstract string Read(byte[] bytes);

        /// <summary>The bits of <paramref name="bytes"/>, little-endian.</summary>
        protected static UInt128 Bits(byte[] bytes)
        {
            UInt128 value = 0;
            for (var index = bytes.Length - 1; index >= 0; index--)
            {
                value = (value << BitsPerByte) | bytes[index];
            }

            return value;
        }
    }

    /// <summary>An integer of <see cref="Format"/>, little-endian, as `i16 @8 39`.</summary>
    private sealed record IntegerPart(long Offset, IntegerFormat Format, Int128 Value) : Part(Offset)
    {
        public override int Width => Format.Bits / BitsPerByte;

        public override string Spelled => $"{Name(Format)} @{Number(Offset)} {Value}";

        public override string? Malformed => Value < Format.Min || Value > Format.Max ? $"its part `{Spelled}` holds a value its format does not" : null;

        public override bool Holds(byte[] bytes) => Decoded(bytes) == Value;

        public override string Read(byte[] bytes) => Decoded(bytes).ToString(CultureInfo.InvariantCulture);

        /// <summary>The integer <paramref name="bytes"/> hold, its sign extended when the format is signed.</summary>
        private Int128 Decoded(byte[] bytes)
        {
            var value = Bits(bytes);
            var bits = bytes.Length * BitsPerByte;
            return Format.Signed && (value >> (bits - 1)) == 1 ? (Int128)value - (Int128.One << bits) : (Int128)value;
        }
    }

    /// <summary>
    /// An IEEE 754 float of <see cref="Format"/>, binary32 or binary64, whose encoding is <see cref="Encoding"/>,
    /// compared bit for bit, so the sign of a 0 and a NaN's sign and payload are checked exactly. A line writes it as a
    /// decimal number, which stands for the value of the format nearest it, as `f32 @4 0.1` or `f64 @8 0.1`; as `inf`
    /// or `-inf`; or as a NaN by its encoding, `nan(0x7fc00000)` or `nan(0x7ff8000000000000)`.
    /// </summary>
    private sealed record FloatPart(long Offset, FloatFormat Format, ulong Encoding) : Part(Offset)
    {
        public override int Width => Format.Bits / BitsPerByte;

        public override string Spelled => $"{FloatMark}{Number(Format.Bits)} @{Number(Offset)} {Float(Format, Encoding)}";

        public override bool Holds(byte[] bytes) => (ulong)Bits(bytes) == Encoding;

        public override string Read(byte[] bytes) => Float(Format, (ulong)Bits(bytes));
    }

    /// <summary>The bytes of <see cref="Text"/>, as `bytes @1 "abc"`.</summary>
    private sealed record TextPart(long Offset, string Text) : Part(Offset)
    {
        public override int Width => Text.Length;

        public override string Spelled => $"{TextFormat} @{Number(Offset)} \"{Text}\"";

        public override bool Holds(byte[] bytes) => bytes.SequenceEqual(System.Text.Encoding.ASCII.GetBytes(Text));

        public override string Read(byte[] bytes) => $"\"{Printed(bytes)}\"";
    }

    /// <summary>
    /// A list's occupancy bits, as `bits @0 1101`: bit i, the bit of slot i, written i-th, `1` set and `0` clear. They
    /// take the bytes that hold the bits written, bit i being bit i mod 8 of byte i / 8, and every bit of those bytes
    /// past the bits written must be clear.
    /// </summary>
    private sealed record BitsPart(long Offset, string Written) : Part(Offset)
    {
        public override int Width => (Written.Length + BitsPerByte - 1) / BitsPerByte;

        public override string Spelled => $"{BitsFormat} @{Number(Offset)} {Written}";

        public override bool Holds(byte[] bytes) => Read(bytes) == Written.PadRight(Width * BitsPerByte, ClearBit);

        public override string Read(byte[] bytes) =>
            string.Concat(Enumerable.Range(0, bytes.Length * BitsPerByte).Select(bit => ((bytes[bit / BitsPerByte] >> (bit % BitsPerByte)) & 1) == 1 ? SetBit : ClearBit));
    }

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

        var parts = Parts(frame.Groups["parts"].Value);
        if (parts is null)
        {
            malformed = "its parts are not `<format> @<offset> <integer>`, `f32 @<offset> <float>`, `f64 @<offset> <float>`, `bytes @<offset> \"<text>\"` or `bits @<offset> <bits>`, one after another, apart by `, `";
            return null;
        }

        var bytes = long.Parse(head.Groups["bytes"].Value, CultureInfo.InvariantCulture);
        if (parts.FirstOrDefault(part => part.Offset + part.Width > bytes) is { } past)
        {
            malformed = $"its part `{past.Spelled}` lies past the local's {Number(bytes)} bytes";
            return null;
        }

        if (parts.FirstOrDefault(part => part.Malformed is not null) is { } outside)
        {
            malformed = outside.Malformed;
            return null;
        }

        (int, int)? declared = head.Groups["line"].Success
            ? (int.Parse(head.Groups["line"].Value, CultureInfo.InvariantCulture), int.Parse(head.Groups["column"].Value, CultureInfo.InvariantCulture))
            : null;
        var point = frame.Groups["point"].Value == EntryPoint ? StackInspector.Point.Entry : StackInspector.Point.Return;
        return new FrameLine(line, new StackInspector.Pause(frame.Groups["function"].Value, point), head.Groups["name"].Value, declared, head.Groups["type"].Value,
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
                return $"at `{label}` at {Pause.At.ToString().ToLowerInvariant()}, `{_name}` holds {part.Read(bytes)} where `{part.Spelled}` says\n" + Dump(reading, offset);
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

    /// <summary>
    /// A float of <paramref name="format"/> by its <paramref name="encoding"/>, as a line spells it: a NaN by its
    /// encoding, a hex digit for each 4 of its bits, an infinity by its sign, and any other value by the shortest
    /// decimal whose nearest value of the format it is, `-0.0` for the negative 0.
    /// </summary>
    private static string Float(FloatFormat format, ulong encoding)
    {
        var value = format.Decode(encoding);
        return double.IsNaN(value) ? $"{NotANumber}(0x{encoding.ToString(Hex(format), CultureInfo.InvariantCulture)})"
            : double.IsInfinity(value) ? (value < 0 ? Minus : string.Empty) + Infinity
            : value == 0 ? (double.IsNegative(value) ? "-0.0" : "0.0")
            : format.Decimal(encoding);
    }

    /// <summary>The hex digits of a NaN's encoding in <paramref name="format"/>: one for each 4 of its bits.</summary>
    private static string Hex(FloatFormat format) => "x" + Number(format.Bits / HexDigitBits);

    private const int HexDigitBits = 4;

    /// <summary>
    /// The encoding of the float of <paramref name="format"/> a line spells as <paramref name="text"/>, as
    /// <see cref="Float(FloatFormat, ulong)"/> spells one; null when it spells none. A decimal is read once, straight
    /// into the format, so it stands for the value of the format nearest it.
    /// </summary>
    private static ulong? Encoding(FloatFormat format, string text)
    {
        if (NanPattern().Match(text) is { Success: true } nan)
        {
            var digits = nan.Groups["bits"].Value;
            var encoding = ulong.Parse(digits, NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture);
            return digits.Length * HexDigitBits == format.Bits && double.IsNaN(format.Decode(encoding)) ? encoding : null;
        }

        if (text == Infinity || text == Minus + Infinity)
        {
            return text == Infinity ? format.Infinity : format.Infinity | format.SignBit;
        }

        return format == FloatFormat.Binary32
            ? float.TryParse(text, Decimals, CultureInfo.InvariantCulture, out var narrow) && float.IsFinite(narrow) ? BitConverter.SingleToUInt32Bits(narrow) : null
            : double.TryParse(text, Decimals, CultureInfo.InvariantCulture, out var wide) && double.IsFinite(wide) ? BitConverter.DoubleToUInt64Bits(wide) : null;
    }

    /// <summary>What a decimal in a line may hold: a sign, a point and an exponent.</summary>
    private const NumberStyles Decimals = NumberStyles.AllowLeadingSign | NumberStyles.AllowDecimalPoint | NumberStyles.AllowExponent;

    private const string NotANumber = "nan";
    private const string Infinity = "inf";
    private const string Minus = "-";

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
            if (match.Groups["float"].Success)
            {
                var format = FloatFormat.Of(int.Parse(match.Groups["floatbits"].Value, CultureInfo.InvariantCulture))!;
                if (Encoding(format, match.Groups["float"].Value) is not { } encoding)
                {
                    return null;
                }

                parts.Add(new FloatPart(offset, format, encoding));
            }
            else if (match.Groups["bits"].Success)
            {
                parts.Add(new BitsPart(offset, match.Groups["bits"].Value));
            }
            else
            {
                parts.Add(match.Groups["text"].Success
                    ? new TextPart(offset, match.Groups["text"].Value)
                    : new IntegerPart(offset, new IntegerFormat(int.Parse(match.Groups["width"].Value, CultureInfo.InvariantCulture), match.Groups["sign"].Value == "i"),
                        Int128.Parse(match.Groups["value"].Value, CultureInfo.InvariantCulture)));
            }

            at += match.Length;
        }

        return parts.Count == 0 ? null : parts;
    }

    [GeneratedRegex(@"^frame fn (?<function>.+?) at (?<point>entry|return): (?<head>.+?) = (?<parts>.+)$")]
    private static partial Regex Frame();

    [GeneratedRegex(@"^(?<name>\S+)(?: (?<line>\d+):(?<column>\d+))? (?<type>.+?) (?<incoming>incoming )?@(?<offset>\d+) \((?<bytes>\d+)\)$")]
    private static partial Regex Head();

    [GeneratedRegex("(?:(?<sign>[iu])(?<width>8|16|32|64) @(?<offset>\\d+) (?<value>-?\\d+)|f(?<floatbits>32|64) @(?<offset>\\d+) (?<float>[^ ,]+)|bytes @(?<offset>\\d+) \"(?<text>[ -!#-~]*)\"|bits @(?<offset>\\d+) (?<bits>[01]+))")]
    private static partial Regex PartPattern();

    [GeneratedRegex("^nan\\(0x(?<bits>[0-9a-f]{8}|[0-9a-f]{16})\\)$")]
    private static partial Regex NanPattern();
}
