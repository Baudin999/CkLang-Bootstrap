using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`let mut? name: Type = value;`</summary>
public sealed class HirLet(HirSpan span, Token? mut, HirBinding binding) : HirStatement(span)
{
    /// <summary>The `mut`, or null.</summary>
    public Token? Mut { get; } = mut;

    public HirBinding Binding { get; } = binding;

    /// <summary>
    /// Whether a call lends it to a mut parameter, so it lies in bytes of its own, a scalar too, where the callee writes
    /// it. The checker writes it.
    /// </summary>
    public Slot<bool> Lent { get; } = new(HirPass.Check, empty: false);

    protected override IEnumerable<HirNode?> Parts() => [Binding];

    protected override IEnumerable<IHirSlot> Slots() => [Lent];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitLet(this);
}
