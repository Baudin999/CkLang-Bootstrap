namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`a::b`, a path, as `Floor::iadd&lt;i8&gt;`; a lone name is one only when it carries type arguments.</summary>
public sealed class HirPath(HirSpan span, IReadOnlyList<HirPathSegment> segments) : HirExpression(span)
{
    public IReadOnlyList<HirPathSegment> Segments { get; } = segments;

    protected override IEnumerable<HirNode?> Parts() => [.. Segments];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitPath(this);
}
