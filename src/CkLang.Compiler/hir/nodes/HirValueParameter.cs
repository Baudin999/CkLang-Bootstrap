using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`a: A`: a value parameter of a function, an operation, a trait's or an impl's method, or an operator.</summary>
public sealed class HirValueParameter(HirSpan span, Token name, HirType type) : HirParameter(span, name)
{
    /// <summary>Its type, which the parser requires.</summary>
    public override HirType Type { get; } = type;

    /// <summary>The parameter it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The declaration whose signature declares it: a function, an operation, a trait's or an impl's method, or an
    /// operator. Lowering names a local by it. The resolver writes it.
    /// </summary>
    public Slot<OwnerSymbol> Owner { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The type of the value it takes. The checker writes it; a tree it refused, or does not read, holds
    /// <see cref="ErrorType"/>: a parameter of a method a trait declares, of a Floor leaf or of an operator, whose types
    /// are read where each is applied.
    /// </summary>
    public Slot<CkType> Stored { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, OwnerSymbol Owner)> Owned() => [(Name, Owner.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol, Owner, Stored];
}
