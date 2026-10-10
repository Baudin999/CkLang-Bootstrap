namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`(a, b: Int) =&gt; { … }`: its parameters, each of which may leave out its type, and its body, which answers a value.</summary>
public sealed class HirLambda(HirSpan span, IReadOnlyList<HirParameter> parameters, HirBlock body) : HirExpression(span)
{
    public IReadOnlyList<HirParameter> Parameters { get; } = parameters;

    public HirBlock Body { get; } = body;

    protected override IEnumerable<HirNode?> Parts() => [.. Parameters, Body];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitLambda(this);
}
