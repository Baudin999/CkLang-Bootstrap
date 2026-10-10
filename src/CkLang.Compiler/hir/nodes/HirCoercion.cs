namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`value::&lt;T&gt;`, a coercion.</summary>
public sealed class HirCoercion : HirExpression
{
    public required HirExpression Value { get; init; }

    public required HirType Target { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitCoercion(this);
}
