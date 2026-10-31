using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A fractional literal as written, negative after its sign: `-2.5` is one value. It writes an exact decimal number,
/// and the checker reads the value it takes in the float type its slot gives it, or in the `Decimal` it takes.
/// </summary>
public sealed class HirFraction(HirSpan span, Token? sign, Token literal) : HirExpression(span)
{
    /// <summary>The `-` before it, or null.</summary>
    public Token? Sign { get; } = sign;

    public Token Literal { get; } = literal;

    /// <summary>
    /// Its value in the float type it takes, the nearest that type holds, as the bits of its encoding in the type's
    /// format. The checker writes it.
    /// </summary>
    public Slot<ulong?> Value { get; } = Slot<ulong?>.Abandonable(HirPass.Check, null);

    /// <summary>
    /// Its value in the `Decimal` it takes, a count of units of 10^-places, negative after its sign. The checker writes
    /// it, and leaves it empty when the literal takes a float type.
    /// </summary>
    public Slot<Int128?> Units { get; } = Slot<Int128?>.Abandonable(HirPass.Check, null);

    /// <summary>Its encoding, once the checker sealed it.</summary>
    public ulong Known => Value.Value ?? throw new InvalidOperationException($"the literal `{Literal.Text}` lies in a tree the checker did not read");

    protected override IEnumerable<HirNode?> Parts() => [];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Value, Units];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitFraction(this);
}
