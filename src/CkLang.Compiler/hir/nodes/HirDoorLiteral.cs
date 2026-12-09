using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A literal written as digits, which a door of the stdlib's `Literal` may take: an integer, `12`, through the door of
/// the newtype it is written where, or a marked literal, `12%`, through the door of the claim that owns its marker. The
/// checker reads its value, and a door, where it goes through one, runs on that value while compiling.
/// </summary>
public abstract class HirDoorLiteral(HirSpan span, Token? sign, Token literal) : HirExpression(span)
{
    /// <summary>The `-` before it, or null.</summary>
    public Token? Sign { get; } = sign;

    /// <summary>Its digits, without its sign and any marker.</summary>
    public Token Literal { get; } = literal;

    /// <summary>Its value, read once from its digits and sign. The checker writes it.</summary>
    public Slot<Int128?> Value { get; } = Slot<Int128?>.Abandonable(HirPass.Check, null);

    /// <summary>
    /// The door it goes through into the newtype it is a value of, or null for a literal that takes its type as it is.
    /// The checker writes it.
    /// </summary>
    public Slot<Door?> Door { get; } = new(HirPass.Check, empty: null);

    /// <summary>Its value, once the checker sealed it.</summary>
    public Int128 Known => Value.Value ?? throw new InvalidOperationException($"the literal `{Literal.Text}` lies in a tree the checker did not read");

    protected override IEnumerable<HirNode?> Parts() => [];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Value, Door];
}
