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
}
