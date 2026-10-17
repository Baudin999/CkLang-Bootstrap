namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `mut { … }`, an imperative region: its body runs top to bottom, and each `target = value` in it is the
/// <see cref="HirWrite"/> `mut target with value` is, so each sees the writes before it. Its body is a block of its own.
/// `mut p { … }` may write only p and its paths.
/// </summary>
public sealed class HirRegion(HirSpan span, HirName? limit, HirBlock body) : HirStatement(span)
{
    /// <summary>The one name the region may write, or null when it may write any `let mut` in scope.</summary>
    public HirName? Limit { get; } = limit;

    public HirBlock Body { get; } = body;

    protected override IEnumerable<HirNode?> Parts() => [Limit, Body];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitRegion(this);
}
