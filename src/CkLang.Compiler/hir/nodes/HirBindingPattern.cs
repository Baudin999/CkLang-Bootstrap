using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `n: Int` or `sq: Square`: a name bound to the whole value of an open type, or to the variant its type names.
/// </summary>
public sealed class HirBindingPattern(HirSpan span, Token name, HirType type) : HirPattern(span)
{
    public Token Name { get; } = name;

    public HirType Type { get; } = type;

    /// <summary>The binding it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The declaration whose code holds it: a function, an operation, a trait's or an impl's method, an operator, or a
    /// constant whose value holds it. Lowering names a local by it. The resolver writes it.
    /// </summary>
    public Slot<OwnerSymbol> Owner { get; } = new(HirPass.Resolve);

    /// <summary>The type of the value it binds. The checker writes it; a tree it refused holds <see cref="ErrorType"/>.</summary>
    public Slot<CkType> Stored { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    protected override IEnumerable<HirNode?> Parts() => [Type];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, OwnerSymbol Owner)> Owned() => [(Name, Owner.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Symbol, Owner, Stored];

    public override T Accept<T>(IHirPatternVisitor<T> visitor) => visitor.VisitBinding(this);
}
