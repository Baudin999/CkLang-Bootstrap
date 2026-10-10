namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// The HIR of a set of files, a project's or the stdlib's units, in the order they were given, and the config file of
/// the environment a project builds in.
/// </summary>
public sealed class HirProgram
{
    public required IReadOnlyList<HirFile> Files { get; init; }

    /// <summary>The project's config file, or null when it has none.</summary>
    public HirConfig? Config { get; init; }
}
