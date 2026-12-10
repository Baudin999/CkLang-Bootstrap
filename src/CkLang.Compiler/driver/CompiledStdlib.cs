using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Mir;
using CkLang.Compiler.Resolve;
using CkLang.Compiler.ToMir;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The stdlib compiled once, for every project a run compiles: its units built into their own HIR, resolved and checked
/// whole, its providers among them, so every fault in it is reported, also in code no program reaches: a project's
/// config only chooses which provider an effect uses. It is held to the invariants once a command holds a project to
/// them. A project's compile extends it and never writes it, so many compiles read one, each on its own thread. What
/// compiling it reported stays with it, and a compile that takes it into another sink reports it there too, so a
/// compile reports what it reported when it built the stdlib itself.
/// </summary>
public sealed class CompiledStdlib
{
    private CompiledStdlib(Stdlib parsed, ErrorSink sink, HirProgram hir, HirFile types)
    {
        Parsed = parsed;
        Sink = sink;
        Hir = hir;
        Types = types;
    }

    /// <summary>The units, read and parsed, and how a program lexes and parses over them.</summary>
    public Stdlib Parsed { get; }

    /// <summary>The sink compiling the stdlib reported into.</summary>
    public ErrorSink Sink { get; }

    /// <summary>The stdlib's program: its units' HIR, which every project's program extends.</summary>
    public HirProgram Hir { get; }

    /// <summary>Types.ck as <see cref="Hir"/> holds it, the unit that declares the types every program needs.</summary>
    public HirFile Types { get; }

    /// <summary>
    /// What resolving the stdlib settled: the names every file sees and the name of every function its units declare,
    /// which every program extends. Null when the resolver refused it: no program is read over it then.
    /// </summary>
    public ResolvedStdlib? Resolved { get; private set; }

    /// <summary>What resolving the stdlib settled, as <see cref="Resolved"/> says.</summary>
    public sealed record ResolvedStdlib(NameResolver.Resolved Names, IReadOnlyDictionary<HirFn, MirFunctionName> Functions);

    /// <summary>What checking the stdlib settled, or null when the check stopped on a fatal refusal: no program is checked over it then.</summary>
    public CheckedStdlib? Checked { get; private set; }

    /// <summary>What compiling the stdlib reported, from building its HIR to checking it, which a compile that takes it reports too.</summary>
    public IReadOnlyList<Diagnostic> Reported { get; private set; } = [];

    /// <summary>
    /// The symbol each declaring name of the stdlib's units holds, by that name, which a project's names may point at.
    /// Found once, the first time a command holds a project to the invariants; none when the resolver refused the
    /// stdlib.
    /// </summary>
    public IReadOnlyDictionary<Token, Symbol> Declared => _declared.Value;

    /// <summary>
    /// Each invariant the stdlib's resolved HIR breaks, or threw on; none when it holds them all or the resolver
    /// refused it. Held once, the first time a command holds a project to the invariants: a compile nobody holds to
    /// them does not pay for them.
    /// </summary>
    public IReadOnlyList<Invariants.Held> Broken => _broken.Value;

    private Lazy<IReadOnlyDictionary<Token, Symbol>> _declared = new(() => new Dictionary<Token, Symbol>());

    private Lazy<IReadOnlyList<Invariants.Held>> _broken = new(() => []);

    /// <summary>
    /// Reads and parses the stdlib in <paramref name="directory"/>, read from <paramref name="within"/> when it is
    /// relative, then compiles it, as <see cref="Compile"/> says,
    /// each refusal reported into <paramref name="sink"/>. Null when it is no directory or a unit is refused.
    /// </summary>
    public static CompiledStdlib? Load(string directory, string within, ErrorSink sink, PhaseClock clock)
    {
        if (Stdlib.Load(directory, within, sink, clock) is not { } parsed)
        {
            return null;
        }

        return Compile(parsed, sink, clock);
    }

    /// <summary>
    /// Compiles <paramref name="stdlib"/>: builds its HIR, resolves it and checks it, each
    /// refusal reported into <paramref name="sink"/>, each step a phase of <paramref name="clock"/>. Null when its HIR
    /// is refused, which no project is built over; a stdlib the resolver or the check refuses is answered, its refusals
    /// with it.
    /// </summary>
    public static CompiledStdlib? Compile(Stdlib stdlib, ErrorSink sink, PhaseClock clock) =>
        Boundary.Run(sink, () => Compiled(stdlib, sink, clock));

    private static CompiledStdlib? Compiled(Stdlib stdlib, ErrorSink sink, PhaseClock clock)
    {
        var before = sink.Count;
        var hir = clock.Measure(PhaseNames.BuildHir, () => HirBuilder.Stdlib(stdlib.Units, stdlib.OperatorTable, sink));
        if (sink.FailedSince(before))
        {
            return null;
        }

        var types = hir.Stdlib.First(unit => unit.Span.File == stdlib.TypesUnit.File);
        var compiled = new CompiledStdlib(stdlib, sink, hir, types);
        var resolved = clock.Measure(PhaseNames.Resolve, () => NameResolver.Stdlib(hir, types, sink));
        if (resolved is null)
        {
            compiled.Reported = sink.Since(before);
            return compiled;
        }

        compiled.Resolved = new ResolvedStdlib(resolved, FunctionNames.Stdlib(hir));

        var names = new Lazy<IdentityRule.Names>(() => IdentityRule.Of(hir));
        compiled._declared = new(() => names.Value.Declared);
        compiled._broken = new(() => Invariants.Hold(hir, () => names.Value, new Dictionary<Token, Symbol>(), sink));
        var check = new StdlibCheck(hir, types, stdlib.Rules, sink);
        compiled.Checked = clock.Measure(PhaseNames.Check, () => Boundary.Run(sink, () => Run(check, sink)));
        compiled.Reported = sink.Since(before);
        return compiled;
    }

    private static CheckedStdlib? Run(StdlibCheck check, ErrorSink sink)
    {
        CheckSteps.Run(check.Pass, check.Steps(), sink);
        return check.Settled();
    }

    /// <summary>
    /// A sink of a compile over this stdlib of its own: over a layer of the stdlib's map, which reads the compile's files
    /// and holds their places, so they go with the compile, and the stdlib's map keeps only the stdlib's.
    /// </summary>
    public ErrorSink CompileSink() => new(Sink.Map.Layer());

    /// <summary>
    /// Reports into <paramref name="sink"/>, a sink other than <see cref="Sink"/>, what parsing and compiling the stdlib
    /// reported, as a compile into it that took the stdlib would have reported building it. The sink holds a diagnostic
    /// once, so a compile that took the parse first reports it once.
    /// </summary>
    public void ReportTo(ErrorSink sink)
    {
        Parsed.ReportTo(sink);
        foreach (var diagnostic in Reported)
        {
            sink.Report(diagnostic);
        }
    }

    /// <summary>
    /// The stdlib a compile into <paramref name="sink"/> compiles against when it parsed <paramref name="over"/>: this
    /// one, taken with what compiling it reported, when <paramref name="over"/> is its own parse, and else
    /// <paramref name="over"/>, units of which replace some of this one's, compiled for that compile alone. Null when
    /// that compile is refused into <paramref name="sink"/>.
    /// </summary>
    public CompiledStdlib? For(Stdlib over, ErrorSink sink, PhaseClock clock)
    {
        if (over != Parsed)
        {
            return Compile(over, sink, clock);
        }

        ReportTo(sink);
        return this;
    }
}
