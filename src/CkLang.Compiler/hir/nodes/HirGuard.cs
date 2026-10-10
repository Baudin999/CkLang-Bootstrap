using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`T is Area and Sides`: the types or traits that guard one type parameter, each after the first with its joiner.</summary>
public sealed class HirGuard(HirSpan span, Token name, HirType first, IReadOnlyList<HirJoinedType> joined) : HirNode(span)
{
    public Token Name { get; } = name;

    public HirType First { get; } = first;

    /// <summary>Each type after the first, with the word before it.</summary>
    public IReadOnlyList<HirJoinedType> Joined { get; } = joined;

    /// <summary>The type parameter it guards. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [First, .. Joined];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];
}
