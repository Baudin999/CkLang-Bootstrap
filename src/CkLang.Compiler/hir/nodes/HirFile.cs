namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One file: its module header and its items in source order.</summary>
public sealed class HirFile : HirNode
{
    public required HirModule Module { get; init; }

    public required IReadOnlyList<HirItem> Items { get; init; }
}
