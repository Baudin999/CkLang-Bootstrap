namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`config { File &lt;- FileSystem }`, the providers of one environment.</summary>
public sealed class HirConfig : HirNode
{
    public required IReadOnlyList<HirConfigBinding> Bindings { get; init; }
}
