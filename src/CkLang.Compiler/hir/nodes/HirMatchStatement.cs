namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A `match` whose value is unused: none of its arms answers a value. Its span is its `match`'s.</summary>
public sealed class HirMatchStatement(HirMatch match) : HirStatement(match.Span)
{
    public HirMatch Match { get; } = match;

    protected override IEnumerable<HirNode?> Parts() => [Match];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitMatchStatement(this);
}
