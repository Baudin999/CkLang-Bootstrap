using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`_`, which binds the value no code reads. A name joined after it names a case, which the checker refuses there.</summary>
public sealed class HirDiscardPattern(HirSpan span, Token name, IReadOnlyList<HirJoinedName> joined) : HirBarePattern(span, name, joined)
{
    /// <summary>The binding it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The function whose body holds the pattern; null where no function does, as in a constant's value. Lowering names
    /// a local by it. The resolver writes it, null included.
    /// </summary>
    public Slot<Symbol?> Owner { get; } = new(HirPass.Resolve);

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, Symbol Owner)> Owned() => Owner.Value is { } owner ? [(Name, owner)] : [];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol, Owner];

    public override T Accept<T>(IHirPatternVisitor<T> visitor) => visitor.VisitDiscard(this);
}
