namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// Traits named in a list, each read as a trait: those a trait composes, `composes Collection&lt;T, size&gt;, Equals`,
/// and those a newtype derives, `derive(Add, Ord)`.
/// </summary>
public sealed class HirTraitList(HirSpan span, IReadOnlyList<HirType> traits) : HirNode(span)
{
    public IReadOnlyList<HirType> Traits { get; } = traits;

    protected override IEnumerable<HirNode?> Parts() => [.. Traits];
}
