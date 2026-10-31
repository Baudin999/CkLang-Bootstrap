using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// An integer type and the values it holds, built from a Floor leaf's `size` and `signed`. An alias is the same type
/// under another name: two integer types are equal when their leaf is, and each prints the name it was written as.
/// Its width in memory is the layout layer's answer.
/// </summary>
public sealed record IntegerType(string Name, string Leaf, int Bits, Int128 Min, Int128 Max) : CkType
{
    public static IntegerType Of(string leaf, int bits, bool signed)
    {
        var format = new IntegerFormat(bits, signed);
        return new(leaf, leaf, bits, format.Min, format.Max);
    }

    /// <summary>The Floor leaf that is the class of Unicode scalar values: an integer in memory, and none in the language.</summary>
    public const string CharName = "Char";

    public bool Signed => Min < 0;

    /// <summary>Whether this is `Char`, which no integer converts into implicitly and which widens into no integer.</summary>
    public bool IsChar => Leaf == CharName;

    /// <summary>The bits and the sign of this type, all the back end reads of it.</summary>
    public IntegerFormat Format => new(Bits, Signed);

    public bool Holds(Int128 value) => value >= Min && value <= Max;

    /// <summary>Whether every value of <paramref name="other"/> is a value of this type.</summary>
    public bool HoldsAll(IntegerType other) => Holds(other.Min) && Holds(other.Max);

    /// <summary>
    /// Whether this type widens into <paramref name="wider"/>: it is strictly wider and holds every value of this one.
    /// Any other pair of integer types narrows, `u64` into `i64` and `byte` into `u8` among them. A Char widens into
    /// nothing and nothing widens into a Char: it is written `::<T>` out of it, and no `::<Char>` is delivered.
    /// </summary>
    public bool WidensInto(IntegerType wider) => !IsChar && !wider.IsChar && wider.Bits > Bits && wider.HoldsAll(this);

    public bool Equals(IntegerType? other) => other is not null && other.Leaf == Leaf;

    public override int GetHashCode() => StringComparer.Ordinal.GetHashCode(Leaf);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitInteger(this);

    public override string ToString() => Name;
}
