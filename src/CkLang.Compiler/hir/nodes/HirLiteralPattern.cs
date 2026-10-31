namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A literal: `0`, an integer, `'a'`, a char, or `true` or `false`, a truth.</summary>
public sealed class HirLiteralPattern(HirSpan span, HirExpression literal) : HirPattern(span)
{
    /// <summary>The literal it matches: a <see cref="HirInteger"/>, a <see cref="HirChar"/> or a <see cref="HirBool"/>.</summary>
    public HirExpression Literal { get; } = literal;

    protected override IEnumerable<HirNode?> Parts() => [Literal];

    public override T Accept<T>(IHirPatternVisitor<T> visitor) => visitor.VisitLiteral(this);
}
