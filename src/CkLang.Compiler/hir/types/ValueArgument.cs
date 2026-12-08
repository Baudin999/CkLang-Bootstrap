using System.Globalization;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// The number a type takes for a value parameter, as 2 of `Decimal&lt;2&gt;`: no value has it as its type, and it stands
/// only among the arguments of a type, where a value parameter, a <see cref="TypeParameter"/> whose
/// <see cref="TypeParameter.Value"/> is its type, may stand for it until a call or an operand pins it. Two are equal when
/// their numbers are, so `Decimal&lt;0x2&gt;` is `Decimal&lt;2&gt;`.
/// </summary>
public sealed record ValueArgument(Int128 Value) : CkType
{
    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitValue(this);

    public override string ToString() => Value.ToString(CultureInfo.InvariantCulture);

    /// <summary>
    /// Whether a size <paramref name="bound"/>, a list's capacity or a type's places, holds <paramref name="measure"/> in
    /// every instance: the measure is the bound, nothing, or a number no greater than the number the bound is. A value
    /// parameter may stand for any number its type holds, so it holds only itself and is held only by itself.
    /// </summary>
    public static bool Holds(CkType bound, CkType measure)
    {
        if (measure == bound)
        {
            return true;
        }

        if (measure is not ValueArgument { Value: var count })
        {
            return false;
        }

        if (count == 0)
        {
            return true;
        }

        if (bound is not ValueArgument { Value: var most })
        {
            return false;
        }

        return count <= most;
    }
}
