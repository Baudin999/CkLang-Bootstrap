using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Resolve;
using CkLang.Compiler.ToMir;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The stdlib compiled once, for every project a run compiles: its units built into their own HIR, resolved, held to
/// the invariants and checked whole, so every fault in it is reported, also in code no program reaches. Its providers
/// depend on the project, so each project builds and checks them itself. A project's compile extends it and never
/// writes it, so many compiles read one, each on its own thread. What compiling it
/// reported stays with it, split by the step that reported it, and each project compiled into another sink reports it
/// there too, at the step that reported it, so a compile reports what it reported when it built the stdlib itself.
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
    public sealed record ResolvedStdlib(NameResolver.Resolved Names, FunctionNames Functions);

    /// <summary>What checking the stdlib settled, or null when the check stopped on a fatal refusal: no program is checked over it then.</summary>
    public CheckedStdlib? Checked { get; private set; }

    /// <summary>What building and resolving the stdlib reported, which every project's load reports.</summary>
    public IReadOnlyList<Diagnostic> Loaded { get; private set; } = [];

    /// <summary>What checking the stdlib reported, which every project's check reports.</summary>
    public IReadOnlyList<Diagnostic> Reported { get; private set; } = [];

    /// <summary>The symbol each declaring name of the stdlib's units holds, by that name, which a project's names may point at.</summary>
    public IReadOnlyDictionary<Token, Symbol> Declared { get; private set; } = new Dictionary<Token, Symbol>();

    /// <summary>Each invariant the stdlib's HIR breaks, or threw on, held once as it was resolved; none when it holds them all.</summary>
    public IReadOnlyList<Invariants.Held> Broken { get; private set; } = [];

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
    /// Compiles <paramref name="stdlib"/>: builds its HIR, resolves it, holds it to the invariants and checks it, each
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
        compiled.Loaded = sink.Since(before);
        if (resolved is null)
        {
            return compiled;
        }

        compiled.Resolved = new ResolvedStdlib(resolved, FunctionNames.Stdlib(hir));

        compiled.Declared = IdentityRule.Declared(hir);
        compiled.Broken = Invariants.Hold(hir, new Dictionary<Token, Symbol>(), sink);
        var reported = sink.Count;
        var check = new StdlibCheck(hir, types, stdlib.Rules, sink);
        compiled.Checked = clock.Measure(PhaseNames.Check, () => Boundary.Run(sink, () => Run(check, sink)));
        compiled.Reported = sink.Since(reported);
        return compiled;
    }

    private static CheckedStdlib? Run(StdlibCheck check, ErrorSink sink)
    {
        CheckSteps.Run(check.Pass, check.Steps(), sink);
        return check.Settled();
    }

    /// <summary>Reports into <paramref name="sink"/> what building and resolving the stdlib reported, unless it reported into that very sink.</summary>
    public void ReportLoaded(ErrorSink sink) => Replay(Loaded, sink);

    /// <summary>Reports into <paramref name="sink"/> what checking the stdlib reported, unless it reported into that very sink.</summary>
    public void ReportChecked(ErrorSink sink) => Replay(Reported, sink);

    private void Replay(IReadOnlyList<Diagnostic> diagnostics, ErrorSink sink)
    {
        if (sink == Sink)
        {
            return;
        }

        foreach (var diagnostic in diagnostics)
        {
            sink.Report(diagnostic);
        }
    }
}
