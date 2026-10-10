namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`match s { | P =&gt; … }`: the subject, and its arms in order.</summary>
public sealed class HirMatch : HirExpression
{
    public required HirExpression Subject { get; init; }

    public required IReadOnlyList<HirMatchArm> Arms { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitMatch(this);
}
