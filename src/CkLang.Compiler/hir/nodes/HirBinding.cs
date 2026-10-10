using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`name: Type = value`, the binding a `let` and a `const` each write: a name, its type, and the value it holds.</summary>
public sealed class HirBinding(HirSpan span, Token name, HirType type, HirExpression value) : HirNode(span)
{
    public Token Name { get; } = name;

    public HirType Type { get; } = type;

    public HirExpression Value { get; } = value;

    /// <summary>The local or the constant it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The function whose signature or body declares it, a lambda's parameter that of the function the lambda is
    /// written in; null where no function does, as in a constant's value. Lowering names a local by it. The resolver
    /// writes it.
    /// </summary>
    public Slot<Symbol?> Owner { get; } = new(HirPass.Resolve, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [Type, Value];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, Symbol Owner)> Owned() => Owner.Value is { } owner ? [(Name, owner)] : [];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol, Owner];
}
