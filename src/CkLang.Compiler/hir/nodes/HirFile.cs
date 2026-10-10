namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One file: its module header and its items in source order.</summary>
public sealed class HirFile(HirSpan span, HirModule module, IReadOnlyList<HirItem> items) : HirNode(span)
{
    public HirModule Module { get; } = module;

    public IReadOnlyList<HirItem> Items { get; } = items;

    protected override IEnumerable<HirNode?> Parts() => [Module, .. Items];
}
