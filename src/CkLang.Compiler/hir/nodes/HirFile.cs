namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// One file: the side of the compile it is on, its module header and its items in source order. Whether it is a header,
/// its module's public surface, the list <see cref="HirProgram"/> holds it in says.
/// </summary>
public sealed class HirFile(HirSpan span, HirSide side, HirModule module, IReadOnlyList<HirItem> items) : HirNode(span)
{
    /// <summary>Whether it is a unit of the stdlib or a file of the project, whose paths name the modules of its own side.</summary>
    public HirSide Side { get; } = side;

    public HirModule Module { get; } = module;

    public IReadOnlyList<HirItem> Items { get; } = items;

    protected override IEnumerable<HirNode?> Parts() => [Module, .. Items];
}
