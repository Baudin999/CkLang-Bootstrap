namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// The HIR of one compile: the stdlib's units and the project's files, each in the order they were given, and the
/// config file of the environment the project builds in. Every compile builds its own, the stdlib's units included, so
/// what a pass writes on a node belongs to that compile alone.
/// </summary>
public sealed class HirProgram(IReadOnlyList<HirFile> stdlib, IReadOnlyList<HirFile> files, HirConfig? config)
{
    /// <summary>Each pass that has run over it, the builder's first: a pass runs once per program.</summary>
    private readonly HashSet<HirPass> _begun = [HirPass.Build];

    /// <summary>The stdlib's units, in the order Floor.ckh, Types.ck, Prelude.ck, Operators.ck.</summary>
    public IReadOnlyList<HirFile> Stdlib { get; } = stdlib;

    /// <summary>The project's files.</summary>
    public IReadOnlyList<HirFile> Files { get; } = files;

    /// <summary>The project's config file, or null when it has none.</summary>
    public HirConfig? Config { get; } = config;

    /// <summary>The root of every tree it holds: each stdlib unit, each project file, then the config file.</summary>
    public IEnumerable<HirNode> Roots => Config is { } environment ? [.. Stdlib, .. Files, environment] : [.. Stdlib, .. Files];

    /// <summary>The phase of <paramref name="pass"/> over this program, which runs once and after the build.</summary>
    public HirPhase Begin(HirPass pass) => _begun.Add(pass)
        ? new HirPhase(pass)
        : throw new InvalidOperationException($"the {pass.Name} pass runs over one program twice");

    /// <summary>Seals <paramref name="phase"/>: every slot of its pass in this program is written or takes its empty value.</summary>
    public void Seal(HirPhase phase)
    {
        foreach (var root in Roots)
        {
            Seal(root, phase);
        }

        phase.End();
    }

    private static void Seal(HirNode node, HirPhase phase)
    {
        node.SealSlots(phase);
        foreach (var child in node.Children)
        {
            Seal(child, phase);
        }
    }
}
