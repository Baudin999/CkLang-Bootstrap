namespace CkLang.Compiler.Hir.Nodes;

/// <summary>An `if` whose value is unused: it needs no `else`, and its branches answer no value. Its span is its `if`'s.</summary>
public sealed class HirIfStatement(HirIf @if) : HirStatement(@if.Span)
{
    public HirIf If { get; } = @if;

    protected override IEnumerable<HirNode?> Parts() => [If];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitIfStatement(this);
}
