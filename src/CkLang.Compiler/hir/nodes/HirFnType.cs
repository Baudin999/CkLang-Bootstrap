namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`(Int, Int) -&gt; Bool` after `Fn`.</summary>
public sealed class HirFnType : HirNode
{
    public required IReadOnlyList<HirTypeArgument> Parameters { get; init; }

    public required HirType Result { get; init; }
}
