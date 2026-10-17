namespace CkLang.Compiler.Foundation;

/// <summary>
/// The bits of an integer type and whether it is signed: what the back end needs of a type a leaf works at, and the
/// values those bits hold.
/// </summary>
public readonly record struct IntegerFormat(int Bits, bool Signed)
{
    /// <summary>The signed 64-bit word the back end carries every integer in.</summary>
    public static IntegerFormat Word { get; } = new(64, Signed: true);

    public Int128 Min => Signed ? -(Int128.One << (Bits - 1)) : Int128.Zero;

    public Int128 Max => Signed ? (Int128.One << (Bits - 1)) - 1 : (Int128.One << Bits) - 1;
}
