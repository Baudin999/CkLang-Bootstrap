using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// An IEEE 754 binary float type, built from a Floor leaf that declares `float: true` and its `size` in bits, which
/// names its <see cref="Format"/>: f32 is binary32 and f64 binary64. Rounding on every operation, NaN and the
/// infinities are what the type means. An alias is the same type under another name: two float types are equal when
/// their leaf is, and each prints the name it was written as. Its width in memory is the layout layer's answer.
/// </summary>
public sealed record FloatType(string Name, string Leaf, FloatFormat Format) : CkType
{
    public static FloatType Of(string leaf, FloatFormat format) => new(leaf, leaf, format);

    /// <summary>
    /// Whether every value of <paramref name="source"/> is a value of this type exactly, so a coercion of it loses
    /// nothing: an integer type all of whose values lie within the integers the format holds, as every i16 is an f32,
    /// or a float type of a format this one holds whole, as every f32 is an f64.
    /// </summary>
    public bool HoldsAll(CkType source) => source switch
    {
        IntegerType integer => Format.HoldsAll(integer.Min, integer.Max),
        FloatType number => Format.HoldsAll(number.Format),
        _ => false,
    };

    public bool Equals(FloatType? other) => other is not null && other.Leaf == Leaf;

    public override int GetHashCode() => StringComparer.Ordinal.GetHashCode(Leaf);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitFloat(this);

    public override string ToString() => Written(Name);
}
