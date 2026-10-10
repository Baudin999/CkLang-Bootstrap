namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`Log` or `console::Terminal`, an effect a row names: a bare name, or a path, which no resolution reaches yet.</summary>
public sealed class HirEffectName(HirSpan span, IReadOnlyList<HirPathSegment> segments) : HirNode(span)
{
    /// <summary>Its names, one for a bare name.</summary>
    public IReadOnlyList<HirPathSegment> Segments { get; } = segments;

    protected override IEnumerable<HirNode?> Parts() => [.. Segments];
}
