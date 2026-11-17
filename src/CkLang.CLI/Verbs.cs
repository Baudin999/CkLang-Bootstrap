using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.CLI;

/// <summary>
/// The verbs, by name. Each returns the process exit status, or null when it stops on what the compile's sink holds,
/// which <see cref="Failures"/> prints. A verb that compiles takes its project as a loader, so a project on disk and a
/// compiler test in memory go through the same verb.
/// </summary>
public static class Verbs
{
    /// <summary>The status of a wrong command line, apart from a program's own failures.</summary>
    public const int UsageStatus = 2;

    public const string CheckVerb = "check";
    public const string BuildVerb = "build";
    public const string RunVerb = "run";
    public const string RoundTripVerb = "roundtrip";
    public const string MemoryVerb = "memory";
    public const string HirVerb = "hir";
    public const string TestVerb = "test";
    public const string InvariantsVerb = "invariants";
    public const string FlowVerb = "flow";
    public const string BinaryVerb = "binary";

    /// <summary>The status of `invariants` when a project breaks one.</summary>
    public const int BrokenStatus = 3;

    private const string CrtFile = "ck_start.s";

    public static IReadOnlyDictionary<string, Func<Options, int>> ByName { get; } =
        new Dictionary<string, Func<Options, int>>(StringComparer.Ordinal)
        {
            [CheckVerb] = options => options.Paths.Select(path => Guard(options, sink => Check(Disk(path, options.Stdlib, sink), Console.Out))).Max(),
            [BuildVerb] = options => Guard(options, sink => Build(options, sink)),
            [RunVerb] = Run,
            [MemoryVerb] = options => Guard(options, sink =>
            {
                var load = Loader(options.Paths[0], ReadTest(options.Paths[0]), options.Stdlib, sink);
                return options.Html ? MemoryPage.Show(load, options.Output, Console.Out, Console.Error)
                    : Memory(load, options.Paths.Skip(1).ToList(), Console.Out);
            }),
            [HirVerb] = options => Guard(options, sink =>
            {
                Func<Project?> load = () => Stdlib.Load(options.Stdlib, sink) is { } stdlib ? Project.Load(options.Paths[0], stdlib, sink) : null;
                return options.Symbols ? Symbols(load, Console.Out) : Hir(load, options.Spans, Console.Out);
            }),
            [RoundTripVerb] = options => options.Paths.Select(path => Guard(options, sink => RoundTrips(path, options.Stdlib, sink))).Max(),
            [TestVerb] = Tests.Run,
            [FlowVerb] = options => Guard(options, sink => Flow(Loader(options.Paths[0], ReadTest(options.Paths[0]), options.Stdlib, sink), Console.Out)),
            [InvariantsVerb] = options => options.Paths.Select(path => Guard(options, sink => Hold(path, options.Stdlib, sink, Console.Out))).Max(),
            [BinaryVerb] = options => Guard(options, sink =>
            {
                if (Toolchain.Open(CrtSource, sink) is not { } opened)
                {
                    return null;
                }

                using var toolchain = opened;
                return Binary(Loader(options.Paths[0], ReadTest(options.Paths[0]), options.Stdlib, sink), toolchain, Console.Out);
            }),
        };

    /// <summary>The crt, which ships beside ckc.</summary>
    public static string CrtSource => Path.Combine(AppContext.BaseDirectory, CrtFile);

    /// <summary>A wrong command line: the error, from a sink of its own, then the usage text, and <see cref="UsageStatus"/>.</summary>
    public static int Refuse(string error)
    {
        var sink = new ErrorSink(new SourceMap());
        sink.Report(error);
        Failures.Print(false, Console.Error, sink, _ => true);
        Console.Error.WriteLine($"\n{Options.Usage}");
        return UsageStatus;
    }

    /// <summary>Runs the verb against a sink of its own, over a map of its own, and prints what stops it to stderr.</summary>
    private static int Guard(Options options, Func<ErrorSink, int?> verb)
    {
        var sink = new ErrorSink(new SourceMap());
        return Failures.Guard(options.Verbose, Console.Error, sink, () => verb(sink));
    }

    /// <summary>The project in <paramref name="project"/>, parsed against <paramref name="stdlib"/> and checked.</summary>
    private static CheckedProject? Checked(SourceTree project, Stdlib stdlib, ErrorSink sink, PhaseClock? clock = null) =>
        Project.Load(project, stdlib, sink, clock) is { } loaded ? CheckedProject.Load(loaded, stdlib) : null;

    /// <summary>
    /// Runs every stage that reports into the sink, to the lowering into LIR, and prints that it is clean when none
    /// refuses. The warnings print after it, as in a build.
    /// </summary>
    public static int? Check(Func<CheckedProject?> load, TextWriter output)
    {
        if (load() is not { } project || Compilation.Check(project) is null)
        {
            return null;
        }

        output.WriteLine($"ckc: {project.Project.Directory} is clean");
        return 0;
    }

    /// <summary>
    /// Prints the layout of every record, local and frame, then every byte the stack takes along its deepest call chain; or the layout of each
    /// one in <paramref name="subjects"/>.
    /// </summary>
    public static int? Memory(Func<CheckedProject?> load, IReadOnlyList<string> subjects, TextWriter output)
    {
        if (load() is not { } project)
        {
            return null;
        }

        IReadOnlyList<string?> wanted = subjects.Count == 0 ? [null] : [.. subjects];
        foreach (var subject in wanted)
        {
            if (project.Memory(subject) is not { } map)
            {
                return null;
            }

            if (map.Entries.Count == 0)
            {
                project.Sink.Report($"{project.Project.Directory} declares no record or local named `{subject}`");
                return null;
            }

            foreach (var entry in map.Entries)
            {
                output.WriteLine(entry.Text);
            }

            if (subject is null)
            {
                output.WriteLine(map.Stack.Text);
            }
        }

        return 0;
    }

    /// <summary>Prints one line per claim a check of the program makes, in each function's source order: proven, failing and answered without a check, or checked at run time.</summary>
    public static int? Flow(Func<CheckedProject?> load, TextWriter output)
    {
        if (load() is not { } project || Compilation.Flow(project) is not { } lines)
        {
            return null;
        }

        foreach (var line in lines)
        {
            output.WriteLine(line);
        }

        return 0;
    }

    /// <summary>
    /// Prints the HIR of the project's files, one line per module header and per item, each node marked with its span
    /// when <paramref name="spans"/>; it needs a parse alone.
    /// </summary>
    public static int? Hir(Func<Project?> load, bool spans, TextWriter output)
    {
        if (load() is not { } project)
        {
            return null;
        }

        foreach (var line in HirPrinter.Lines(project.Hir, spans))
        {
            output.WriteLine(line);
        }

        return 0;
    }

    /// <summary>
    /// Holds the project in <paramref name="directory"/> to the one set <see cref="Invariants"/> holds every compiler test
    /// to; prints every violation, and answers <see cref="BrokenStatus"/> when there is one. What an invariant threw is a
    /// defect of the compiler, reported into the sink, and hides no violation and no other throw.
    /// </summary>
    private static int? Hold(string directory, string stdlib, ErrorSink sink, TextWriter output)
    {
        if (Stdlib.Load(stdlib, sink) is not { } loaded || Project.Load(directory, loaded, sink) is not { } project)
        {
            return null;
        }

        var held = Invariants.Hold(project, loaded);
        foreach (var rule in held)
        {
            foreach (var violation in rule.Violations)
            {
                output.WriteLine($"invariants: {rule.Invariant}: {violation}");
            }
        }

        Invariants.Report(held, project);
        var broken = held.Count(rule => rule.Violations.Count > 0);
        output.WriteLine(broken == 0 ? $"invariants: {directory} holds them all" : $"invariants: {directory} breaks {broken}");
        return broken == 0 ? 0 : BrokenStatus;
    }

    /// <summary>
    /// Prints what every name of the project's files resolved to, one line per name in source order, then every name the
    /// resolver refused, the stdlib's included; it needs a parse alone.
    /// </summary>
    public static int? Symbols(Func<Project?> load, TextWriter output)
    {
        if (load() is not { } project)
        {
            return null;
        }

        foreach (var line in SymbolPrinter.Lines(project.Hir, project.Sink))
        {
            output.WriteLine(line);
        }

        foreach (var refusal in project.Refusals)
        {
            output.WriteLine(SymbolPrinter.Refusal(refusal, project.Sink));
        }

        return 0;
    }

    /// <summary>
    /// Builds the program into the toolchain's scratch directory and prints the stack the built binary asks the crt to
    /// map and commit, read from the binary itself, apart from the compiler's account of it.
    /// </summary>
    public static int? Binary(Func<CheckedProject?> load, Toolchain toolchain, TextWriter output)
    {
        if (Built(load, toolchain) is not { } binary)
        {
            return null;
        }

        output.WriteLine(BinaryStack.Line(binary));
        return 0;
    }

    /// <summary>
    /// The binary of the program, built into the toolchain's scratch directory under its project's name; null when it
    /// does not load or does not build, and why is in the sink.
    /// </summary>
    private static string? Built(Func<CheckedProject?> load, Toolchain toolchain)
    {
        if (load() is not { } project)
        {
            return null;
        }

        var binary = Path.Combine(toolchain.Scratch, ProjectName(project.Project.Directory));
        return Compilation.Build(project, toolchain, binary) ? binary : null;
    }

    /// <summary>
    /// Builds the program into the toolchain's scratch directory and runs the binary through <paramref name="execute"/>,
    /// which answers its status, or null when it did not start. Answers the program's status, or null when the build
    /// fails or the program does not start, why in the sink, and the report line, which the caller prints after the
    /// sink.
    /// </summary>
    public static (int? Status, string Report) Run(Func<CheckedProject?> load, Toolchain toolchain, Func<string, int?> execute, PhaseClock clock)
    {
        var started = clock.Time.GetTimestamp();
        if (Built(load, toolchain) is not { } binary)
        {
            return (null, RunReport.BuildFailed(clock.Time.GetElapsedTime(started)));
        }

        var built = clock.Time.GetElapsedTime(started);
        started = clock.Time.GetTimestamp();
        if (clock.Measure(PhaseReport.RunPhase, () => execute(binary)) is not { } ran)
        {
            return (null, RunReport.NotStarted(built));
        }

        return (ran, RunReport.Ran(built, clock.Time.GetElapsedTime(started), ran));
    }

    /// <summary>The tree of one file, a config file or a program, or null when it is refused into <paramref name="sink"/>.</summary>
    public static Node? Parsed(Stdlib stdlib, SourceText file, ErrorSink sink) =>
        Project.IsConfig(file.Path) ? stdlib.ParseConfig(file, sink) : stdlib.Parse(file, sink);

    private static int? Build(Options options, ErrorSink sink)
    {
        var clock = new PhaseClock(TimeProvider.System);
        var directory = options.Paths[0];
        if (Disk(directory, options.Stdlib, sink, clock)() is not { } project)
        {
            return null;
        }

        if (Toolchain.Open(CrtSource, sink, clock) is not { } toolchain)
        {
            return null;
        }

        using (toolchain)
        {
            if (!Compilation.Build(project, toolchain, options.Output ?? ProjectName(directory)))
            {
                return null;
            }
        }

        ShowPhases(options, clock);
        return 0;
    }

    /// <summary>With `--verbose`, prints to stderr the phases of the compile <paramref name="cold"/> ran beside those of the same compile run again in this process.</summary>
    private static void ShowPhases(Options options, PhaseClock cold)
    {
        if (!options.Verbose)
        {
            return;
        }

        Console.Error.WriteLine(PhaseReport.Table(options.Startup, cold.Phases, Warm(options).Phases));
    }

    /// <summary>
    /// Compiles the program of <paramref name="options"/> once more into a toolchain of its own, in the same process, so
    /// every method the first compile ran is already compiled. Its sink is its own: whatever it reports, the first
    /// compile reported already.
    /// </summary>
    private static PhaseClock Warm(Options options)
    {
        var clock = new PhaseClock(TimeProvider.System);
        var sink = new ErrorSink(new SourceMap());
        var path = options.Paths[0];
        if (Toolchain.Open(CrtSource, sink, clock) is not { } opened)
        {
            return clock;
        }

        using var toolchain = opened;
        Built(Loader(path, ReadTest(path), options.Stdlib, sink, clock), toolchain);
        return clock;
    }

    /// <summary>
    /// Builds and runs the program, then reports on stderr, after what the sink holds. Exits with the program's status,
    /// or 1 when the build fails. A `.cktest` file is split into its pages in memory first.
    /// </summary>
    private static int Run(Options options)
    {
        string? report = null;
        var started = false;
        var clock = new PhaseClock(TimeProvider.System);
        var status = Guard(options, sink =>
        {
            var readStarted = clock.Time.GetTimestamp();
            var path = options.Paths[0];
            var test = ReadTest(path);
            var setup = clock.Time.GetElapsedTime(readStarted);
            if (Toolchain.Open(CrtSource, sink, clock) is not { } opened)
            {
                return null;
            }

            using var toolchain = opened;
            (var ran, report) = Run(Loader(path, test, options.Stdlib, sink, clock), toolchain, binary => Toolchain.Execute(binary, sink), clock);
            report = test is null ? report : RunReport.Framed(report, setup);
            started = ran is not null;
            return ran;
        });
        if (report is not null)
        {
            Console.Error.WriteLine(report);
        }

        if (started)
        {
            ShowPhases(options, clock);
        }

        return status;
    }

    /// <summary>
    /// A stdlib unit's tree is the one the stdlib was loaded with; a config file is read as one, and any other file as
    /// a program.
    /// </summary>
    private static int? RoundTrips(string path, string stdlib, ErrorSink sink)
    {
        if (Stdlib.Load(stdlib, sink) is not { } loaded)
        {
            return null;
        }

        var unit = loaded.Units.FirstOrDefault(unit => Path.GetFullPath(unit.File.Path) == Path.GetFullPath(path));
        if ((unit ?? Parsed(loaded, sink.Map.Load(path), sink)) is not { } tree)
        {
            return null;
        }

        if (Verified(tree, sink) is null)
        {
            return null;
        }

        Console.WriteLine($"roundtrip: {path} is exact");
        return 0;
    }

    /// <summary>0 when <paramref name="tree"/> prints back to its exact bytes, else null, the failure reported into <paramref name="sink"/>.</summary>
    public static int? Verified(Node tree, ErrorSink sink)
    {
        if (RoundTrip.Verify(tree) is not { } failure)
        {
            return 0;
        }

        sink.Report(failure);
        return null;
    }

    /// <summary>The compiler test at <paramref name="path"/>, split into its pages in memory, or null for a project directory.</summary>
    private static CkTest? ReadTest(string path) => CkTest.Is(path) ? CkTest.Read(path, CkTest.NameOf(path)) : null;

    /// <summary>The project at <paramref name="path"/>: <paramref name="test"/>'s pages when it is a compiler test, else the directory.</summary>
    private static Func<CheckedProject?> Loader(string path, CkTest? test, string stdlib, ErrorSink sink, PhaseClock? clock = null) =>
        test is null ? Disk(path, stdlib, sink, clock) : InMemory(test, stdlib, sink, clock);

    /// <summary>The project in <paramref name="directory"/> against the stdlib in <paramref name="stdlib"/>, loaded when called.</summary>
    private static Func<CheckedProject?> Disk(string directory, string stdlib, ErrorSink sink, PhaseClock? clock = null) => () =>
        Stdlib.Load(stdlib, sink, clock) is { } loaded && Project.Load(directory, loaded, sink, clock) is { } project ? CheckedProject.Load(project, loaded) : null;

    /// <summary>The compiler test's project against the stdlib in <paramref name="stdlib"/>, loaded when called.</summary>
    private static Func<CheckedProject?> InMemory(CkTest test, string stdlib, ErrorSink sink, PhaseClock? clock = null) => () =>
        Stdlib.Load(stdlib, sink, clock) is { } loaded && test.Over(loaded, sink) is { } over ? Checked(test.Project(sink.Map), over, sink, clock) : null;

    public static string ProjectName(string directory) =>
        Path.GetFileName(Path.TrimEndingDirectorySeparator(Path.GetFullPath(directory)));
}
