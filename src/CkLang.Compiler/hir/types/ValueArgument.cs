using System.Globalization;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// The value a type takes for a value parameter, as 2 of `Decimal&lt;2&gt;` or `USD` of `Money&lt;USD, 2&gt;`: no value
/// has it as its type, and it stands only among the arguments of a type, where a value parameter, a
/// <see cref="TypeParameter"/> whose <see cref="TypeParameter.Value"/> is its type, may stand for it until a call or an
/// operand pins it. A number of an integer type is its number; a variant of an enumeration, a data type whose variants
/// carry nothing, is its <see cref="Variant"/>, at its place among them. Two are equal when their numbers and variants
/// are, so `Decimal&lt;0x2&gt;` is `Decimal&lt;2&gt;`.
/// </summary>
public sealed record ValueArgument(Int128 Value) : CkType
{
    /// <summary>The variant it is, `Currency::USD`, at its place among its data type's variants; null for a number.</summary>
    public RecordType? Variant { get; init; }

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitValue(this);

    protected override string Spelled(Func<CkType, string> part) => Variant?.Declared ?? Value.ToString(CultureInfo.InvariantCulture);

    /// <summary>
    /// Whether a size <paramref name="bound"/>, a list's capacity or a type's places, holds <paramref name="measure"/> in
    /// every instance: the measure is at most the bound whatever numbers their value parameters stand for, the one
    /// comparison of sizes, which a subtraction a type takes is held to as well. So 3 fits 5, `n` fits `n + m`, and `n`
    /// fits no `m` but itself. A bound is a size that stands, never below zero, so a measure of at most 0 fits every
    /// bound, `64 - n` too.
    /// </summary>
    public static bool Holds(CkType bound, CkType measure)
    {
        if (measure == bound)
        {
            return true;
        }

        if (ComputedSize.Read(measure) is not { } counted)
        {
            return false;
        }

        if (counted.AtMost(Polynomial.Number(0)))
        {
            return true;
        }

        if (ComputedSize.Read(bound) is not { } most)
        {
            return false;
        }

        return counted.AtMost(most);
    }
}
