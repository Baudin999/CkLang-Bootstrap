using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`n: Shape` or `sq: Square`: a name bound to the whole value, or to the variant its type names.</summary>
public sealed class HirBindingPattern(HirSpan span, Token name, HirType type) : HirPattern(span)
{
    public Token Name { get; } = name;

    public HirType Type { get; } = type;

    /// <summary>The binding it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Type];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];

    public override T Accept<T>(IHirPatternVisitor<T> visitor) => visitor.VisitBinding(this);
}
