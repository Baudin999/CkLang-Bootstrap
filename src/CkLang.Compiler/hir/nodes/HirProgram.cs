namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// The HIR of one compile: the stdlib's units and the project's files, each in the order they were given, and the
/// config file of the environment the project builds in. Every compile builds its own, the stdlib's units included, so
/// what a pass writes on a node belongs to that compile alone.
/// </summary>
public sealed class HirProgram
{
    /// <summary>The stdlib's units, in the order Floor.ckh, Types.ck, Prelude.ck, Operators.ck.</summary>
    public required IReadOnlyList<HirFile> Stdlib { get; init; }

    /// <summary>The project's files.</summary>
    public required IReadOnlyList<HirFile> Files { get; init; }

    /// <summary>The project's config file, or null when it has none.</summary>
    public HirConfig? Config { get; init; }
}
