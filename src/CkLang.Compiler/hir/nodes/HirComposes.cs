namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`composes Collection&lt;T, size&gt;, Equals`: the traits a trait or a newtype composes.</summary>
public sealed class HirComposes(HirSpan span, IReadOnlyList<HirType> traits) : HirNode(span)
{
    public IReadOnlyList<HirType> Traits { get; } = traits;

    protected override IEnumerable<HirNode?> Parts() => [.. Traits];
}
