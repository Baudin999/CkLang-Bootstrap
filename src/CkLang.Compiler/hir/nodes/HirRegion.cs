namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `mut { … }`, an imperative region: its body runs top to bottom, and each `target = value` in it is the
/// <see cref="HirWrite"/> `mut target with value` is, so each sees the writes before it. Its body is a block of its own.
/// </summary>
public sealed class HirRegion(HirSpan span, HirBlock body) : HirStatement(span)
{
    public HirBlock Body { get; } = body;

    protected override IEnumerable<HirNode?> Parts() => [Body];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitRegion(this);
}
