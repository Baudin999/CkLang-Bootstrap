namespace CkLang.Compiler.Foundation;

/// <summary>
/// The bits of an integer type and whether it is signed: what the back end needs of a type a leaf works at, and the
/// values those bits hold.
/// </summary>
public readonly record struct IntegerFormat(int Bits, bool Signed)
{
    /// <summary>The bits of a word: the widest integer formats, i64's and u64's, and the slot every scalar local takes.</summary>
    public const int WordBits = 64;

    /// <summary>The format of the word's width that is signed as <paramref name="signed"/> says: i64's or u64's.</summary>
    public static IntegerFormat Word(bool signed) => new(WordBits, signed);

    public Int128 Min => Signed ? -(Int128.One << (Bits - 1)) : Int128.Zero;

    public Int128 Max => Signed ? (Int128.One << (Bits - 1)) - 1 : (Int128.One << Bits) - 1;

    /// <summary>
    /// The format a sum, difference, product, negation or signed quotient at this format answers in, past which it
    /// raises: its own at the width of the word, so a u64 sum raises on its carry and an i64 sum on its signed overflow,
    /// and for a narrower format the signed word, which holds every value of it. A value past a narrower format but
    /// inside the signed word is checked to fit after the leaf.
    /// </summary>
    public IntegerFormat Answers => Bits == WordBits ? this : Word(signed: true);
}
