using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`n: Shape` or `sq: Square`: a name bound to the whole value, or to the variant its type names.</summary>
public sealed class HirBindingPattern(HirSpan span, Token name, HirType type) : HirPattern(span)
{
    public Token Name { get; } = name;

    public HirType Type { get; } = type;

    protected override IEnumerable<HirNode?> Parts() => [Type];

    public override T Accept<T>(IHirPatternVisitor<T> visitor) => visitor.VisitBinding(this);
}
