using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A name a loop binds for each iteration, the element or its index. It is read only.</summary>
public sealed class HirLoopVariable(HirSpan span, Token name) : HirNode(span), IHirElement
{
    public Token Name { get; } = name;

    /// <summary>The loop variable it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The declaration whose code holds it: a function, an operation, a trait's or an impl's method, an operator, or a
    /// constant whose value holds it. Lowering names a local by it. The resolver writes it.
    /// </summary>
    public Slot<OwnerSymbol> Owner { get; } = new(HirPass.Resolve);

    /// <summary>The type of the value it binds. The checker writes it; a tree it refused holds <see cref="ErrorType"/>.</summary>
    public Slot<CkType> Stored { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    /// <summary>
    /// For the element a `mut for` walks, the name the list it walks is rooted in, out to the outermost list: the name a
    /// write of the element writes, since the element lies in that list. Null for any other loop variable. The checker
    /// writes it.
    /// </summary>
    public Slot<HirName?> LiesIn { get; } = Slot<HirName?>.Abandonable(HirPass.Check, null);

    protected override IEnumerable<HirNode?> Parts() => [];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, OwnerSymbol Owner)> Owned() => [(Name, Owner.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol, Owner, Stored, LiesIn];
}
