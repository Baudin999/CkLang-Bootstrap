using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`n: Shape` or `sq: Square`: a name bound to the whole value, or to the variant its type names.</summary>
public sealed class HirBindingPattern(HirSpan span, Token name, HirType type) : HirPattern(span)
{
    public Token Name { get; } = name;

    public HirType Type { get; } = type;

    /// <summary>The binding it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The function whose body holds the pattern; null where no function does, as in a constant's value. Lowering names
    /// a local by it. The resolver writes it, null included.
    /// </summary>
    public Slot<Symbol?> Owner { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Type];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, Symbol Owner)> Owned() => Owner.Value is { } owner ? [(Name, owner)] : [];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol, Owner];

    public override T Accept<T>(IHirPatternVisitor<T> visitor) => visitor.VisitBinding(this);
}
