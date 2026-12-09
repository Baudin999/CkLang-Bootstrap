using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `n: Int` or `sq: Square`: a name bound to the whole value of an open type, or to the variant its type names. Inside
/// another pattern it may leave its type out, as `v` in `Some(v)`, and binds the value there.
/// </summary>
public sealed class HirBindingPattern(HirSpan span, Token name, HirType? type) : HirPattern(span), IHirLocalPattern, IHirElement
{
    public Token Name { get; } = name;

    /// <summary>Its type, or null for a binding inside another pattern that writes none.</summary>
    public HirType? Type { get; } = type;

    /// <summary>The binding it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The declaration whose code holds it: a function, an operation, a trait's or an impl's method, an operator, or a
    /// constant whose value holds it. Lowering names a local by it. The resolver writes it.
    /// </summary>
    public Slot<OwnerSymbol> Owner { get; } = new(HirPass.Resolve);

    /// <summary>The type of the value it binds. The checker writes it; a tree it refused holds <see cref="ErrorType"/>.</summary>
    public Slot<CkType> Stored { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    /// <summary>
    /// For the slot a `mut match` binds as `Some(slot)`, the name the list it lies in is rooted in, out to the outermost
    /// list: the name a write of the slot writes. Null for any other binding, which binds a copy or a place it reads.
    /// The checker writes it.
    /// </summary>
    public Slot<HirName?> LiesIn { get; } = Slot<HirName?>.Abandonable(HirPass.Check, null);

    protected override IEnumerable<HirNode?> Parts() => [Type];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, OwnerSymbol Owner)> Owned() => [(Name, Owner.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Symbol, Owner, Stored, LiesIn];

    public override T Accept<T>(IHirPatternVisitor<T> visitor) => visitor.VisitBinding(this);
}
