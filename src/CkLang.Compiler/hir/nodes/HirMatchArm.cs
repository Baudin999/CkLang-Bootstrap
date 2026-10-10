namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`| pattern where T is P =&gt; body`, one arm of a match.</summary>
public sealed class HirMatchArm(HirSpan span, HirPattern pattern, HirWhere? @where, HirBlock body) : HirNode(span)
{
    public HirPattern Pattern { get; } = pattern;

    public HirWhere? Where { get; } = @where;

    public HirBlock Body { get; } = body;

    protected override IEnumerable<HirNode?> Parts() => [Pattern, Where, Body];
}
