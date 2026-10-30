using System.Globalization;
using System.Numerics;

namespace CkLang.Compiler.Foundation;

/// <summary>
/// An IEEE 754 binary interchange format, the one place a float's width is answered for: binary32, f32's, or
/// binary64, f64's, by its <see cref="Bits"/>, and the bits of its significand, <see cref="Precision"/>, its hidden bit
/// counted. A value of the format is held as the bits of its encoding, read as an unsigned integer. Every layer asks it
/// which integers the format holds exactly, the encoding of a value and the value of an encoding; reading a decimal
/// written in source text is the lexer's. There are the two formats alone, so each is equal only to itself.
/// </summary>
public sealed class FloatFormat
{
    private const int Binary32Bits = 32;
    private const int Binary64Bits = 64;
    private const string Shortest = "R";

    /// <summary>IEEE 754's binary32: 32 bits, 24 of significand.</summary>
    public static FloatFormat Binary32 { get; } = new(Binary32Bits, 24);

    /// <summary>IEEE 754's binary64: 64 bits, 53 of significand.</summary>
    public static FloatFormat Binary64 { get; } = new(Binary64Bits, 53);

    private FloatFormat(int bits, int precision)
    {
        Bits = bits;
        Precision = precision;
    }

    public int Bits { get; }

    /// <summary>The bits of the significand, its hidden bit counted: every integer within 2 to that power of zero is a value of the format exactly.</summary>
    public int Precision { get; }

    /// <summary>The format of <paramref name="bits"/> bits, or null when IEEE 754 declares no binary format this compiler delivers of that width.</summary>
    public static FloatFormat? Of(int bits) => bits switch
    {
        Binary32Bits => Binary32,
        Binary64Bits => Binary64,
        _ => null,
    };

    /// <summary>The sign bit of an encoding, the one bit a negation flips: the encoding of -0, which sets it alone.</summary>
    public ulong SignBit => 1UL << (Bits - 1);

    /// <summary>
    /// The encoding of the largest finite value: every exponent bit but the lowest set, and every bit of the
    /// significand the encoding stores, which is <see cref="Precision"/> less its hidden bit.
    /// </summary>
    public ulong Largest => SignBit - 1 - (1UL << (Precision - 1));

    /// <summary>The encoding of the positive infinity, the one after <see cref="Largest"/>: every exponent bit set, and no bit of the significand.</summary>
    public ulong Infinity => Largest + 1;

    /// <summary>
    /// The value of the format nearest the integer <paramref name="value"/>, a tie going to the one whose significand
    /// is even, as IEEE 754 rounds. Every Int128 lies inside the range of either format, so the answer is finite.
    /// </summary>
    public BigInteger Nearest(Int128 value)
    {
        var magnitude = BigInteger.Abs(value);
        var dropped = (int)magnitude.GetBitLength() - Precision;
        if (dropped <= 0)
        {
            return value;
        }

        var kept = magnitude >> dropped;
        var rest = magnitude - (kept << dropped);
        var half = BigInteger.One << (dropped - 1);
        if (rest > half || (rest == half && !kept.IsEven))
        {
            kept += 1;
        }

        var nearest = kept << dropped;
        return value < 0 ? -nearest : nearest;
    }

    /// <summary>Whether the integer <paramref name="value"/> is a value of the format exactly, as 2^60 is and 2^53 + 1 is no binary64.</summary>
    public bool Holds(Int128 value) => Nearest(value) == value;

    /// <summary>
    /// Whether every integer from <paramref name="least"/> to <paramref name="greatest"/> is a value of the format
    /// exactly: each lies within 2 to the <see cref="Precision"/> of zero, past which the next integer is none.
    /// </summary>
    public bool HoldsAll(Int128 least, Int128 greatest)
    {
        var exact = Int128.One << Precision;
        return least >= -exact && greatest <= exact;
    }

    /// <summary>
    /// Whether every value of <paramref name="other"/> is a value of this format exactly: its significand fits, and so
    /// do the bits of its exponent, the rest of its encoding but the sign, as every binary32 is a binary64.
    /// </summary>
    public bool HoldsAll(FloatFormat other) => other.Precision <= Precision && other.Bits - other.Precision <= Bits - Precision;

    /// <summary>The encoding of the integer <paramref name="value"/>, which the format holds exactly.</summary>
    public ulong Encode(Int128 value) => Holds(value)
        ? Encode((double)value)
        : throw new InvalidOperationException($"compiler bug: {value} is no binary{Bits} exactly, and only an integer the format holds is encoded");

    /// <summary>Whether <paramref name="encoding"/> is a finite value, neither an infinity nor a NaN.</summary>
    public bool Finite(ulong encoding) => double.IsFinite(Decode(encoding));

    /// <summary>The value <paramref name="encoding"/> holds, as the binary64 equal to it: every binary32 is one exactly.</summary>
    public double Decode(ulong encoding) => this == Binary32 ? BitConverter.UInt32BitsToSingle((uint)encoding) : BitConverter.UInt64BitsToDouble(encoding);

    /// <summary>The shortest decimal whose nearest value of the format is the finite value <paramref name="encoding"/> holds.</summary>
    public string Decimal(ulong encoding) => this == Binary32
        ? BitConverter.UInt32BitsToSingle((uint)encoding).ToString(Shortest, CultureInfo.InvariantCulture)
        : BitConverter.UInt64BitsToDouble(encoding).ToString(Shortest, CultureInfo.InvariantCulture);

    /// <summary>The encoding of <paramref name="value"/>, a value of the format exactly.</summary>
    private ulong Encode(double value) => this == Binary32 ? BitConverter.SingleToUInt32Bits((float)value) : BitConverter.DoubleToUInt64Bits(value);

    public override string ToString() => $"binary{Bits}";
}
