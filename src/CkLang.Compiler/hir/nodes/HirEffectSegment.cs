using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One name of an effect a row names, which takes no type arguments: the parser refuses them.</summary>
public sealed class HirEffectSegment(HirSpan span, Token name) : HirNode(span)
{
    public Token Name { get; } = name;

    /// <summary>What this name refers to. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];
}
