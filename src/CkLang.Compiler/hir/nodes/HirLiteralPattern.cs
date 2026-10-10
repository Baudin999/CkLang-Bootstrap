namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`0`, an integer.</summary>
public sealed class HirLiteralPattern(HirSpan span, HirInteger literal) : HirPattern(span)
{
    public HirInteger Literal { get; } = literal;

    protected override IEnumerable<HirNode?> Parts() => [Literal];

    public override T Accept<T>(IHirPatternVisitor<T> visitor) => visitor.VisitLiteral(this);
}
