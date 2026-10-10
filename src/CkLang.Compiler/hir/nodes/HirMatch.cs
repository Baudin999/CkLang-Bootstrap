namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`match s { | P =&gt; … }`: the subject, and its arms in order.</summary>
public sealed class HirMatch(HirSpan span, HirExpression subject, IReadOnlyList<HirMatchArm> arms) : HirExpression(span)
{
    public HirExpression Subject { get; } = subject;

    public IReadOnlyList<HirMatchArm> Arms { get; } = arms;

    protected override IEnumerable<HirNode?> Parts() => [Subject, .. Arms];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitMatch(this);
}
