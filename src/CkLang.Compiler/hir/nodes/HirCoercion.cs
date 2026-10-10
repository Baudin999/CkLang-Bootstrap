namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`value::&lt;T&gt;`, a coercion.</summary>
public sealed class HirCoercion(HirSpan span, HirExpression value, HirType target) : HirExpression(span)
{
    public HirExpression Value { get; } = value;

    public HirType Target { get; } = target;

    protected override IEnumerable<HirNode?> Parts() => [Value, Target];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitCoercion(this);
}
