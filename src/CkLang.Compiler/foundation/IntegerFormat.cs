using System.Numerics;

namespace CkLang.Compiler.Foundation;

/// <summary>
/// The bits of an integer type and whether it is signed: what the back end needs of a type a leaf works at, and the
/// values those bits hold.
/// </summary>
public readonly record struct IntegerFormat(int Bits, bool Signed)
{
    /// <summary>The format of the word's width that is signed as <paramref name="signed"/> says: i64's or u64's.</summary>
    public static IntegerFormat Word(bool signed) => new(Foundation.Word.Bits, signed);

    public Int128 Min => Signed ? -(Int128.One << (Bits - 1)) : Int128.Zero;

    public Int128 Max => Signed ? (Int128.One << (Bits - 1)) - 1 : (Int128.One << Bits) - 1;

    /// <summary>
    /// Whether <paramref name="value"/>, an exact answer, is one of the format's values: read as the word that holds it
    /// first, so no bound is made a big integer for each answer.
    /// </summary>
    public bool Holds(BigInteger value)
    {
        if (!Words.Hold(value))
        {
            return false;
        }

        var word = (Int128)value;
        return word >= Min && word <= Max;
    }
}
