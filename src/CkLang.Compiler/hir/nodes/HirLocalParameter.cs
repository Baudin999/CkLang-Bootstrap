using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A parameter whose value a body reads: a <see cref="HirValueParameter"/> of a function, an operation, a trait's or an
/// impl's method or an operator, or a <see cref="HirLambdaParameter"/>. It declares a local, which a call passes, and is
/// the one kind of parameter whose type may be `Fn`.
/// </summary>
public abstract class HirLocalParameter(HirSpan span, Token name) : HirParameter(span, name)
{
    /// <summary>The parameter it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The declaration whose code holds it: a function, an operation, a trait's or an impl's method, an operator, or a
    /// constant whose value holds the lambda it belongs to. Lowering names a local by it. The resolver writes it.
    /// </summary>
    public Slot<OwnerSymbol> Owner { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The type of the value it takes. The checker writes it; a tree it refused, or does not read, holds
    /// <see cref="ErrorType"/>: a parameter of a Floor leaf or of an operator, whose types are read where each is applied.
    /// </summary>
    public Slot<CkType> Stored { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    /// <summary>Whether it is mut, so a call lends it the place its argument names; only a value parameter may be.</summary>
    public virtual bool IsMut => false;

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, OwnerSymbol Owner)> Owned() => [(Name, Owner.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol, Owner, Stored];
}
