namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// The HIR of one compile. The stdlib's program holds the stdlib's units the same for every project, and is built,
/// resolved and checked once. A project's program extends it: it holds the stdlib's units that provide an effect, which
/// depend on the project, its roster and its config, and the project's files, the config file of the environment the
/// project builds in first among them, so the names of its types are the first to mean something. It reads the units
/// of the stdlib's program, which it never writes. Each phase that writes its slots is minted by it and sealed by it,
/// over the trees it holds itself, and reads every slot the phase of the same pass over the stdlib's sealed.
/// </summary>
public sealed class HirProgram
{
    /// <summary>Each pass that has run over it, the builder's first, with its phase: a pass runs once per program.</summary>
    private readonly Dictionary<HirPass, HirPhase> _begun = [];

    private HirProgram(HirProgram? @base) => Base = @base;

    /// <summary>The stdlib's program this one extends, or null for the stdlib's own.</summary>
    public HirProgram? Base { get; }

    /// <summary>The stdlib's units it holds itself, in the ordinal order of their file names.</summary>
    public IReadOnlyList<HirFile> Units { get; private set; } = [];

    /// <summary>Every stdlib unit it reads: the units of the stdlib's program, then its own.</summary>
    public IReadOnlyList<HirFile> Stdlib => [.. Base?.Units ?? [], .. Units];

    /// <summary>The project's files: its environment when it has one, then its headers, then its `.ck` files.</summary>
    public IReadOnlyList<HirFile> Files { get; private set; } = [];

    /// <summary>The project's `.ck` files, which give each function its body: its files that are no header.</summary>
    public IReadOnlyList<HirFile> Sources => [.. Files.Where(file => !file.Header)];

    /// <summary>Who provides which effect, across the stdlib's units and the project's files.</summary>
    public Providers Providers { get; private set; } = new([]);

    /// <summary>The value of the project's config file, or null when it has none.</summary>
    public HirConfig? Config => Files.SelectMany(file => file.Items).OfType<HirConfig>().FirstOrDefault();

    /// <summary>The root of every tree it holds itself: its stdlib units, then its project files.</summary>
    public IReadOnlyList<HirFile> Roots => [.. Units, .. Files];

    /// <summary>
    /// The stdlib's program, which <paramref name="build"/> makes in the phase of the builder: its units, built, and
    /// the providers they declare.
    /// </summary>
    public static HirProgram Build(Func<HirPhase, (IReadOnlyList<HirFile> Units, Providers Providers)> build)
    {
        var program = new HirProgram(null);
        var phase = program.Begin(HirPass.Build);
        (program.Units, program.Providers) = build(phase);
        program.Seal(phase);
        return program;
    }

    /// <summary>
    /// The project's program over <paramref name="stdlib"/>, the stdlib's, which <paramref name="build"/> makes in the
    /// phase of the builder: the stdlib's units it holds itself, the project's files, built, and the providers across
    /// both.
    /// </summary>
    public static HirProgram Extend(HirProgram stdlib,
        Func<HirPhase, (IReadOnlyList<HirFile> Units, IReadOnlyList<HirFile> Files, Providers Providers)> build)
    {
        if (stdlib.Base is not null)
        {
            throw new InvalidOperationException("a project's program extends the stdlib's, and no other project's");
        }

        var program = new HirProgram(stdlib);
        var phase = program.Begin(HirPass.Build);
        (program.Units, program.Files, program.Providers) = build(phase);
        program.Seal(phase);
        return program;
    }

    /// <summary>
    /// The phase of <paramref name="pass"/> over this program, which runs once, and reads what the sealed phase of the
    /// same pass over its base wrote. A project's pass runs only over a stdlib that pass sealed.
    /// </summary>
    public HirPhase Begin(HirPass pass)
    {
        if (_begun.ContainsKey(pass))
        {
            throw new InvalidOperationException($"the {pass.Name} pass runs over one program twice");
        }

        HirPhase? under = null;
        if (Base is not null)
        {
            under = Base.Phase(pass);
            if (under is not { Sealed: true })
            {
                throw new InvalidOperationException($"the {pass.Name} pass runs over a project whose stdlib it has not sealed");
            }
        }

        var phase = new HirPhase(this, pass, under);
        _begun.Add(pass, phase);
        return phase;
    }

    /// <summary>The phase of <paramref name="pass"/> over this program, or null when the pass has not begun.</summary>
    public HirPhase? Phase(HirPass pass) => _begun.GetValueOrDefault(pass);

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
