namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// An IEEE 754 binary float type, built from a Floor leaf that declares `float: true` and its `size` in bits. Rounding
/// on every operation, NaN and the infinities are what the type means. An alias is the same type under another name:
/// two float types are equal when their leaf is, and each prints the name it was written as. Its width in memory is
/// the layout layer's answer. Every float leaf the stdlib declares is binary64, which <see cref="Binary64Bits"/> names
/// and the loading of the stdlib's leaves holds.
/// </summary>
public sealed record FloatType(string Name, string Leaf, int Bits) : CkType
{
    /// <summary>The bits of IEEE 754's binary64, the one float format the stdlib declares.</summary>
    public const int Binary64Bits = 64;

    /// <summary>
    /// The bits of binary64's significand, its hidden bit counted. Every integer within 2 to that power of zero is a
    /// value of the type exactly.
    /// </summary>
    public const int Precision = 53;

    public static FloatType Of(string leaf, int bits) => new(leaf, leaf, bits);

    /// <summary>
    /// Whether every value of <paramref name="integer"/> is a value of this type exactly, so a coercion of it loses
    /// nothing: every one lies within 2 to the <see cref="Precision"/> of zero, past which some integer is no binary64.
    /// </summary>
    public bool HoldsAll(IntegerType integer)
    {
        var exact = Int128.One << Precision;
        return integer.Min >= -exact && integer.Max <= exact;
    }

    /// <summary>
    /// Whether the integer <paramref name="value"/> is a value of this type exactly: the binary64 nearest it is it,
    /// as 2^60 is and 2^53 + 1 is not. The nearest to the greatest Int128 is 2^127, past every Int128, so it is not.
    /// </summary>
    public static bool Holds(Int128 value)
    {
        var nearest = (double)value;
        return nearest < Math.ScaleB(1, Int128Bits - 1) && (Int128)nearest == value;
    }

    private const int Int128Bits = 128;

    public bool Equals(FloatType? other) => other is not null && other.Leaf == Leaf;

    public override int GetHashCode() => StringComparer.Ordinal.GetHashCode(Leaf);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitFloat(this);

    public override string ToString() => Name;
}
