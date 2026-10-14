namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// An `if` whose value is unused: it needs no `else`, and its branches answer no value. Its span is its `if`'s. One the
/// source writes at the end of a block whose value is unused <see cref="Ends"/> that block, and runs as the block's
/// last part rather than a statement of its own.
/// </summary>
public sealed class HirIfStatement(HirIf @if, bool ends) : HirStatement(@if.Span)
{
    public HirIf If { get; } = @if;

    /// <summary>Whether the source writes it as the tail of its block, or a comprehension's filter, rather than as a statement.</summary>
    public bool Ends { get; } = ends;

    protected override IEnumerable<HirNode?> Parts() => [If];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitIfStatement(this);
}
