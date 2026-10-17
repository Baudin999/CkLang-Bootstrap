using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`name: value` in a record literal or in a write's field list.</summary>
public sealed class HirFieldValue(HirSpan span, Token name, HirExpression value) : HirNode(span)
{
    public Token Name { get; } = name;

    public HirExpression Value { get; } = value;

    /// <summary>The field it writes. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Value];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];
}
