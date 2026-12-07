namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// The HIR of one compile: the stdlib's units and the project's files, each in the order they were given, and the
/// config file of the environment the project builds in. Every compile builds its own, the stdlib's units included, so
/// what a pass writes on a node belongs to that compile alone. Each phase that writes its slots is minted by it and
/// sealed by it.
/// </summary>
public sealed class HirProgram
{
    /// <summary>Each pass that has run over it, the builder's first: a pass runs once per program.</summary>
    private readonly HashSet<HirPass> _begun = [];

    private HirProgram()
    {
    }

    /// <summary>The stdlib's units, in the order Floor.ckh, Types.ck, Prelude.ck, Operators.ck.</summary>
    public IReadOnlyList<HirFile> Stdlib { get; private set; } = [];

    /// <summary>The project's headers, its `.ckh` files: each module's public surface, each function by its signature alone.</summary>
    public IReadOnlyList<HirFile> Headers { get; private set; } = [];

    /// <summary>The project's `.ck` files, which give each function its body.</summary>
    public IReadOnlyList<HirFile> Sources { get; private set; } = [];

    /// <summary>Every file of the project, its headers, then its `.ck` files, for a pass that reads both alike.</summary>
    public IReadOnlyList<HirFile> Files => [.. Headers, .. Sources];

    /// <summary>The project's config file, or null when it has none.</summary>
    public HirConfig? Config { get; private set; }

    /// <summary>The root of every tree it holds: each stdlib unit, each project file, then the config file.</summary>
    public IEnumerable<HirNode> Roots => Config is { } environment ? [.. Stdlib, .. Files, environment] : [.. Stdlib, .. Files];

    /// <summary>
    /// The program <paramref name="build"/> makes in the phase of the builder, which the program begins before the build
    /// and seals once it holds the units, the headers, the `.ck` files and the config file built.
    /// </summary>
    public static HirProgram Build(Func<HirPhase, (IReadOnlyList<HirFile> Stdlib, IReadOnlyList<HirFile> Headers, IReadOnlyList<HirFile> Sources, HirConfig? Config)> build)
    {
        var program = new HirProgram();
        var phase = program.Begin(HirPass.Build);
        (program.Stdlib, program.Headers, program.Sources, program.Config) = build(phase);
        program.Seal(phase);
        return program;
    }

    /// <summary>The phase of <paramref name="pass"/> over this program, which runs once.</summary>
    public HirPhase Begin(HirPass pass) => _begun.Add(pass)
        ? new HirPhase(this, pass)
        : throw new InvalidOperationException($"the {pass.Name} pass runs over one program twice");

    /// <summary>Seals <paramref name="phase"/>, one this program began: every slot of its pass in this program is written or takes its empty value.</summary>
    public void Seal(HirPhase phase) => Seal(phase, []);

    /// <summary>
    /// Seals <paramref name="phase"/> as <see cref="Seal(HirPhase)"/> does, and abandons each root of
    /// <paramref name="abandoned"/> in the same walk instead: <see cref="HirNode.Abandon"/>.
    /// </summary>
    public void Seal(HirPhase phase, IEnumerable<HirNode> abandoned)
    {
        if (phase.Program != this)
        {
            throw new InvalidOperationException($"a phase of the {phase.Pass.Name} pass is sealed by a program it does not run over");
        }

        var abandons = abandoned.ToHashSet(ReferenceEqualityComparer.Instance);
        foreach (var root in Roots)
        {
            if (abandons.Contains(root))
            {
                root.Abandon(phase);
            }
            else
            {
                root.Seal(phase);
            }
        }

        phase.End();
    }
}
