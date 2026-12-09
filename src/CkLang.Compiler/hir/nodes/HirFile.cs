namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// One file: the side of the compile it is on, whether it is its module's header, its module header and its items in
/// source order. A header is a project's `.ckh` file, its module's public surface: what another module reaches through
/// the module's path is exactly what a header of it declares, each function by its signature alone.
/// </summary>
public sealed class HirFile(HirSpan span, HirSide side, bool header, HirModule module, IReadOnlyList<HirItem> items, bool roster = false)
    : HirNode(span)
{
    /// <summary>Whether it is a unit of the stdlib or a file of the project, whose paths name the modules of its own side.</summary>
    public HirSide Side { get; } = side;

    /// <summary>Whether it is a header of the project, whose functions are signatures its module's `.ck` files give bodies.</summary>
    public bool Header { get; } = header;

    /// <summary>
    /// Whether it is the roster the compiler makes in the module `config`, `impl Roster&lt;Listed&gt;` of the actors
    /// the config lists: it reaches every actor of the project, which the config names by its name alone. No name a
    /// user writes stands in it, so no user code reaches past a header through it.
    /// </summary>
    public bool Roster { get; } = roster;

    public HirModule Module { get; } = module;

    public IReadOnlyList<HirItem> Items { get; } = items;

    protected override IEnumerable<HirNode?> Parts() => [Module, .. Items];
}
