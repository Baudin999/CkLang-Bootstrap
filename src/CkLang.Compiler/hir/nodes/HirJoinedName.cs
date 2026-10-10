using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A name after the first in a pattern on traits, with the word that joins it, as `and Sides`.</summary>
public sealed class HirJoinedName(HirSpan span, Token joiner, Token name) : HirNode(span)
{
    public Token Joiner { get; } = joiner;

    public Token Name { get; } = name;

    /// <summary>The case it names, open. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];
}
