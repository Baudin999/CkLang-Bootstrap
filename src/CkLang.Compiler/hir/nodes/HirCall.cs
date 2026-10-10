namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`callee(a, b)`: a call through a name, a path, or a field, as `t.area()`.</summary>
public sealed class HirCall : HirExpression
{
    public required HirExpression Callee { get; init; }

    public required IReadOnlyList<HirExpression> Arguments { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitCall(this);
}
