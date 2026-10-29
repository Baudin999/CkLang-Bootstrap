using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`v` of `Some(v)`, or `r` of `Circle { r }`: a name a variant pattern binds, to a value or to a field.</summary>
public sealed class HirPatternValue(HirSpan span, Token name, HirType? type) : HirParameter(span, name)
{
    /// <summary>Its type, or null when none is written.</summary>
    public override HirType? Type { get; } = type;

    /// <summary>Whether it is `_`, as in `Some(_)`, which binds the value no code reads.</summary>
    public bool Discarded => Name.Is(Syntax.Discard);

    /// <summary>The binding it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The declaration whose code holds it: a function, an operation, a trait's or an impl's method, an operator, or a
    /// constant whose value holds it. Lowering names a local by it. The resolver writes it.
    /// </summary>
    public Slot<OwnerSymbol> Owner { get; } = new(HirPass.Resolve);

    /// <summary>The type of the value it binds. The checker writes it; a tree it refused holds <see cref="ErrorType"/>.</summary>
    public Slot<CkType> Stored { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, OwnerSymbol Owner)> Owned() => [(Name, Owner.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol, Owner, Stored];
}
