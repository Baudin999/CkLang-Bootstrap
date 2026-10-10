using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One parameter, field or binding: its name, and its type when written.</summary>
public sealed class HirParameter(HirSpan span, Token name, HirType? type) : HirNode(span)
{
    public Token Name { get; } = name;

    public HirType? Type { get; } = type;

    /// <summary>What it declares: a parameter, a type parameter, a field or a binding; or, among the type parameters of a variant, the one of its data type it names. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The function whose signature or body declares it, as a parameter or a pattern's binding, a lambda's parameter that
    /// of the function the lambda is written in; null for a field, a type parameter, and where no function does, as in a
    /// constant's value. Lowering names a local by it. The resolver writes it.
    /// </summary>
    public Slot<Symbol?> Owner { get; } = new(HirPass.Resolve, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [Type];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, Symbol Owner)> Owned() => Owner.Value is { } owner ? [(Name, owner)] : [];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol, Owner];
}
