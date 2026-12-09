using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`name: Type = value`, the binding a `let` writes: a name, its type, and the value it holds.</summary>
public sealed class HirBinding(HirSpan span, Token name, HirType? type, HirExpression value) : HirNode(span)
{
    public Token Name { get; } = name;

    /// <summary>The type it writes, or null where it leaves it out and takes its value's.</summary>
    public HirType? Type { get; } = type;

    public HirExpression Value { get; } = value;

    /// <summary>The local it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The declaration whose code holds the `let`: a function, an operation, a trait's or an impl's method, an
    /// operator, or a constant whose value holds it. Lowering names a local by it. The resolver writes it.
    /// </summary>
    public Slot<OwnerSymbol> Owner { get; } = new(HirPass.Resolve);

    /// <summary>The type of the value it binds. The checker writes it; a tree it refused holds <see cref="ErrorType"/>.</summary>
    public Slot<CkType> Stored { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    protected override IEnumerable<HirNode?> Parts() => [Type, Value];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, OwnerSymbol Owner)> Owned() => [(Name, Owner.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol, Owner, Stored];
}
