namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`config { File &lt;- FileSystem }`, the providers of one environment.</summary>
public sealed class HirConfig(HirSpan span, IReadOnlyList<HirConfigBinding> bindings) : HirNode(span)
{
    public IReadOnlyList<HirConfigBinding> Bindings { get; } = bindings;

    protected override IEnumerable<HirNode?> Parts() => [.. Bindings];
}
