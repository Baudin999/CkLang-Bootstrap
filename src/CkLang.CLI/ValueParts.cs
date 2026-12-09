using System.Globalization;
using System.Text.RegularExpressions;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// The parts a `frame` or a `state` line of a compiler test writes of what it reads, as tests/cktest/README.md defines
/// them: `i16 @8 39`, `f64 @8 0.1`, `bytes @1 "abc"` or `bits @0 1101`, apart by `, `. Each is a width of bytes at an
/// offset in what the line reads, and the value they hold: an integer stored as its format says, a float compared bit
/// for bit, a run of bytes, or a list's occupancy bits. The values come from the line, never from the binary.
/// </summary>
public static partial class ValueParts
{
    /// <summary>What apart one part from the next in a line.</summary>
    public const string Separator = ", ";

    private const string TextFormat = "bytes";
    private const string BitsFormat = "bits";
    private const char SetBit = '1';
    private const char ClearBit = '0';
    private const string FloatMark = "f";

    /// <summary>One part of a value: <see cref="Width"/> bytes at <see cref="Offset"/> in it, and the value they hold.</summary>
    public abstract record Part(long Offset)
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
                value = (value << Word.ByteBits) | bytes[index];
            }

            return value;
        }
    }

    /// <summary>An integer of <see cref="Format"/>, little-endian, as `i16 @8 39`.</summary>
    private sealed record IntegerPart(long Offset, IntegerFormat Format, Int128 Value) : Part(Offset)
    {
        public override int Width => Format.Bits / Word.ByteBits;

        public override string Spelled => $"{Name(Format)} @{Number(Offset)} {Value}";

        public override string? Malformed => Value < Format.Min || Value > Format.Max ? $"its part `{Spelled}` holds a value its format does not" : null;

        public override bool Holds(byte[] bytes) => Decoded(bytes) == Value;

        public override string Read(byte[] bytes) => Decoded(bytes).ToString(CultureInfo.InvariantCulture);

        /// <summary>The integer <paramref name="bytes"/> hold, its sign extended when the format is signed.</summary>
        private Int128 Decoded(byte[] bytes)
        {
            var value = Bits(bytes);
            var bits = bytes.Length * Word.ByteBits;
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
        public override int Width => Format.Bits / Word.ByteBits;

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
        public override int Width => (Written.Length + Word.ByteBits - 1) / Word.ByteBits;

        public override string Spelled => $"{BitsFormat} @{Number(Offset)} {Written}";

        public override bool Holds(byte[] bytes) => Read(bytes) == Written.PadRight(Width * Word.ByteBits, ClearBit);

        public override string Read(byte[] bytes) =>
            string.Concat(Enumerable.Range(0, bytes.Length * Word.ByteBits).Select(bit => ((bytes[bit / Word.ByteBits] >> (bit % Word.ByteBits)) & 1) == 1 ? SetBit : ClearBit));
    }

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

    public static string Number(long value) => value.ToString(CultureInfo.InvariantCulture);

    /// <summary>The parts of <paramref name="text"/> in order, or null when it is not one part after another.</summary>
    public static List<Part>? Parse(string text)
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

    /// <summary>
    /// The parts <paramref name="text"/> writes of <paramref name="holder"/>, a thing of <paramref name="bytes"/> bytes,
    /// or null with <paramref name="malformed"/> saying why it writes none.
    /// </summary>
    public static List<Part>? Within(string text, long bytes, string holder, out string? malformed)
    {
        malformed = null;
        var parts = Parse(text);
        if (parts is null)
        {
            malformed = "its parts are not `<format> @<offset> <integer>`, `f32 @<offset> <float>`, `f64 @<offset> <float>`, `bytes @<offset> \"<text>\"` or `bits @<offset> <bits>`, one after another, apart by `, `";
            return null;
        }

        if (parts.FirstOrDefault(part => part.Offset + part.Width > bytes) is { } past)
        {
            malformed = $"its part `{past.Spelled}` lies past {holder}'s {Number(bytes)} bytes";
            return null;
        }

        if (parts.FirstOrDefault(part => part.Malformed is not null) is { } outside)
        {
            malformed = outside.Malformed;
            return null;
        }

        return parts;
    }

    /// <summary>
    /// Why the bytes <paramref name="reading"/> holds from <paramref name="offset"/>, <paramref name="length"/> of them,
    /// are not what each of <paramref name="parts"/> says, with the bytes the first run read: a part's bytes the two runs
    /// read apart hold no value the program wrote. <paramref name="where"/> says where the reading was made and
    /// <paramref name="holder"/> what holds the bytes. Null when every part holds.
    /// </summary>
    public static string? Disagreement(IReadOnlyList<Part> parts, StackInspector.Reading reading, long offset, long length, string where, string holder)
    {
        foreach (var part in parts)
        {
            if (reading.Bytes(offset + part.Offset, part.Width) is not { } bytes)
            {
                return $"{where}, the bytes of `{part.Spelled}` hold no value the program wrote: the two runs read them apart, under two paints\n" + Dump(reading, offset, length, holder);
            }

            if (!part.Holds(bytes))
            {
                return $"{where}, {holder} holds {part.Read(bytes)} where `{part.Spelled}` says\n" + Dump(reading, offset, length, holder);
            }
        }

        return null;
    }

    private static string Dump(StackInspector.Reading reading, long offset, long length, string holder) =>
        $"the machine holds {holder} as {string.Join(' ', reading.First.Skip((int)offset).Take((int)length).Select(value => value.ToString("x2", CultureInfo.InvariantCulture)))}";

    [GeneratedRegex("(?:(?<sign>[iu])(?<width>8|16|32|64) @(?<offset>\\d+) (?<value>-?\\d+)|f(?<floatbits>32|64) @(?<offset>\\d+) (?<float>[^ ,]+)|bytes @(?<offset>\\d+) \"(?<text>[ -!#-~]*)\"|bits @(?<offset>\\d+) (?<bits>[01]+))")]
    private static partial Regex PartPattern();

    [GeneratedRegex("^nan\\(0x(?<bits>[0-9a-f]{8}|[0-9a-f]{16})\\)$")]
    private static partial Regex NanPattern();
}
