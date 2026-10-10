namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`s is P` or `s is not P`, a type test that answers a Bool.</summary>
public sealed class HirTypeTest(HirSpan span, HirExpression subject, bool negated, HirPattern pattern) : HirExpression(span)
{
    public HirExpression Subject { get; } = subject;

    /// <summary>Whether `not` negates the test.</summary>
    public bool Negated { get; } = negated;

    /// <summary>The case tested, read as a match arm reads its pattern.</summary>
    public HirPattern Pattern { get; } = pattern;

    protected override IEnumerable<HirNode?> Parts() => [Subject, Pattern];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitTypeTest(this);
}
