using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A name a loop binds for each iteration, the element or its index. It is read only.</summary>
public sealed class HirLoopVariable(HirSpan span, Token name) : HirNode(span)
{
    public Token Name { get; } = name;

    /// <summary>The loop variable it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The function whose signature or body declares it, a lambda's parameter that of the function the lambda is
    /// written in; null where no function does, as in a constant's value. Lowering names a local by it. The resolver
    /// writes it.
    /// </summary>
    public Slot<Symbol?> Owner { get; } = new(HirPass.Resolve, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, Symbol Owner)> Owned() => Owner.Value is { } owner ? [(Name, owner)] : [];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol, Owner];
}
