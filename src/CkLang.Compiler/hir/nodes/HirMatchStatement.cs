namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A `match` whose value is unused: none of its arms answers a value. Its span is its `match`'s. One the source writes at
/// the end of a block whose value is unused <see cref="Ends"/> that block, and runs as the block's last part rather than
/// a statement of its own.
/// </summary>
public sealed class HirMatchStatement(HirMatch match, bool ends) : HirStatement(match.Span)
{
    public HirMatch Match { get; } = match;

    /// <summary>Whether the source writes it as the tail of its block rather than as a statement.</summary>
    public bool Ends { get; } = ends;

    protected override IEnumerable<HirNode?> Parts() => [Match];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitMatchStatement(this);
}
