namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`callee(a, b)`: a call through a name, a path, or a field, as `t.area()`.</summary>
public sealed class HirCall(HirSpan span, HirExpression callee, IReadOnlyList<HirExpression> arguments) : HirExpression(span)
{
    public HirExpression Callee { get; } = callee;

    public IReadOnlyList<HirExpression> Arguments { get; } = arguments;

    protected override IEnumerable<HirNode?> Parts() => [Callee, .. Arguments];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitCall(this);
}
