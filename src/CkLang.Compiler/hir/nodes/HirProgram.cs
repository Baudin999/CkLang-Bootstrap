namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// The HIR of one compile: the stdlib's units and the project's files, each in the order they were given, and the
/// config file of the environment the project builds in. Every compile builds its own, the stdlib's units included, so
/// what a pass writes on a node belongs to that compile alone.
/// </summary>
public sealed class HirProgram(IReadOnlyList<HirFile> stdlib, IReadOnlyList<HirFile> files, HirConfig? config)
{
    /// <summary>The stdlib's units, in the order Floor.ckh, Types.ck, Prelude.ck, Operators.ck.</summary>
    public IReadOnlyList<HirFile> Stdlib { get; } = stdlib;

    /// <summary>The project's files.</summary>
    public IReadOnlyList<HirFile> Files { get; } = files;

    /// <summary>The project's config file, or null when it has none.</summary>
    public HirConfig? Config { get; } = config;

    /// <summary>The root of every tree it holds: each stdlib unit, each project file, then the config file.</summary>
    public IEnumerable<HirNode> Roots => Config is { } environment ? [.. Stdlib, .. Files, environment] : [.. Stdlib, .. Files];
}
