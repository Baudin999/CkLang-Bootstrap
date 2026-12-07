namespace CkLang.Compiler.Foundation;

/// <summary>
/// The word, the one unit CkLang counts a value in: the widest integer formats, i64's and u64's, the slot every scalar
/// local takes, and what a `push` or a `call` takes on the stack. A word is counted in bytes, the unit memory is
/// addressed in, so the bits of a byte live here beside it. Every layer reads both from here and states neither again.
/// </summary>
public static class Word
{
    /// <summary>The bits of a byte.</summary>
    public const int ByteBits = 8;

    /// <summary>The bits of a word.</summary>
    public const int Bits = 64;

    /// <summary>The bytes of a word.</summary>
    public const int Bytes = Bits / ByteBits;

    /// <summary>The bits of half a word, i32's and u32's.</summary>
    public const int HalfBits = Bits / 2;

    /// <summary>The bits of a quarter of a word, i16's and u16's.</summary>
    public const int QuarterBits = Bits / 4;

    /// <summary>The widths of the integer formats, in bits, widest first: a word, its half, its quarter and a byte.</summary>
    public static IReadOnlyList<int> Widths { get; } = [Bits, HalfBits, QuarterBits, ByteBits];
}
