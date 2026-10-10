namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`(a, b: Int) =&gt; { … }`: its parameters, each of which may leave out its type, and its body, which answers a value.</summary>
public sealed class HirLambda : HirExpression
{
    public required IReadOnlyList<HirParameter> Parameters { get; init; }

    public required HirBlock Body { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitLambda(this);
}
