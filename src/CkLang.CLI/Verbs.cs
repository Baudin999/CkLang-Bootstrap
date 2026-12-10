using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;
using CkLang.IDE.Server;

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
    public const string AssemblyVerb = "assembly";
    public const string HirVerb = "hir";
    public const string TestVerb = "test";
    public const string InvariantsVerb = "invariants";
    public const string FlowVerb = "flow";
    public const string BinaryVerb = "binary";
    public const string BatchVerb = "batch";
    public const string IdeVerb = "ide";
    public const string ServeVerb = "serve";

    /// <summary>The status of `invariants` when a project breaks one.</summary>
    public const int BrokenStatus = 3;

    private const string CrtFile = "ck_start.s";

    public static IReadOnlyDictionary<string, Func<Options, TimeSpan, Invocation, int>> ByName { get; } =
        new Dictionary<string, Func<Options, TimeSpan, Invocation, int>>(StringComparer.Ordinal)
        {
            [BuildVerb] = (options, startup, here) => Guard(options, here, sink => Build(options, startup, here, sink)),
            [RunVerb] = Run,
            [ServeVerb] = (options, _, here) => Guard(options, here, sink => Serve(options, here, sink)),
            [CheckVerb] = (options, _, here) =>
                options.Paths.Select(path => Guard(options, here, sink => Check(Disk(here, path, options.Stdlib, sink, PhaseClock.Unmeasured), here.Output))).Max(),
            [MemoryVerb] = (options, _, here) => Guard(options, here, sink =>
            {
                var load = Loader(here, options.Paths[0], options.Stdlib, sink, PhaseClock.Unmeasured);
                return options.Html ? MemoryPage.Show(load, options.Output, here)
                    : Memory(load, options.Paths.Skip(1).ToList(), MemoryTable.Lines, here.Output);
            }),
            [AssemblyVerb] = (options, _, here) => Guard(options, here, sink =>
            {
                var load = Loader(here, options.Paths[0], options.Stdlib, sink, PhaseClock.Unmeasured);
                var subject = options.Paths.Skip(1).FirstOrDefault();
                return Assembly(load, subject, here.Output);
            }),
            [HirVerb] = (options, _, here) => Guard(options, here, sink =>
            {
                Func<Project?> load = () => Parsed(here, options.Paths[0], options.Stdlib, sink);
                return options.Symbols ? Symbols(load, here.Output) : Hir(load, options.Spans, here.Output);
            }),
            [RoundTripVerb] = (options, _, here) => options.Paths.Select(path => Guard(options, here, sink => RoundTrips(here, path, options.Stdlib, sink))).Max(),
            [TestVerb] = Tests.Run,
            [BatchVerb] = Batch.Run,
            [IdeVerb] = (options, _, here) => Ide.Run(here.Read(options.Paths[0]), here.Read(options.Stdlib), options.Port, here.Output, here.Errors),
            [FlowVerb] = (options, _, here) =>
                Guard(options, here, sink => Flow(Loader(here, options.Paths[0], options.Stdlib, sink, PhaseClock.Unmeasured), here.Output)),
            [InvariantsVerb] = (options, _, here) => options.Paths.Select(path => Guard(options, here, sink => Hold(here, path, options.Stdlib, sink))).Max(),
            [BinaryVerb] = (options, _, here) => Guard(options, here, sink =>
            {
                if (Toolchain.Open(CrtSource, sink, PhaseClock.Unmeasured) is not { } opened)
                {
                    return null;
                }

                using var toolchain = opened;
                return Binary(Loader(here, options.Paths[0], options.Stdlib, sink, PhaseClock.Unmeasured), toolchain, here.Output);
            }),
        };

    /// <summary>
    /// The command <paramref name="args"/>, a verb and its arguments, run as `ckc` runs it, where
    /// <paramref name="here"/> says; answers its exit status.
    /// </summary>
    public static int Command(IReadOnlyList<string> args, TimeSpan startup, Invocation here)
    {
        var (options, error) = Options.Parse(args, here);
        if (options is null)
        {
            return Refuse(here, error);
        }

        if (!ByName.TryGetValue(options.Verb, out var verb))
        {
            return Refuse(here, $"unknown verb `{options.Verb}`");
        }

        return verb(options, startup, here);
    }

    /// <summary>The crt, which ships beside ckc.</summary>
    public static string CrtSource => Path.Combine(AppContext.BaseDirectory, CrtFile);

    /// <summary>A wrong command line: the error, from a sink of its own, then the usage text, and <see cref="UsageStatus"/>.</summary>
    public static int Refuse(Invocation here, string error)
    {
        var sink = new ErrorSink(new SourceMap());
        sink.Report(error, ErrorCodes.Usage);
        Failures.Print(false, here.Errors, sink, _ => true);
        here.Errors.WriteLine($"\n{Options.Usage}");
        return UsageStatus;
    }

    /// <summary>Runs the verb against a sink of its own, as <paramref name="here"/> makes it, and prints what stops it to its stderr.</summary>
    private static int Guard(Options options, Invocation here, Func<ErrorSink, int?> verb)
    {
        var sink = here.Sink();
        return Failures.Guard(options.Verbose, here.Errors, sink, () => verb(sink));
    }

    /// <summary>The project in <paramref name="project"/>, parsed against <paramref name="stdlib"/> and checked.</summary>
    private static CheckedProject? Checked(SourceTree project, CompiledStdlib stdlib, ErrorSink sink, PhaseClock clock) =>
        Project.Load(project, stdlib, sink, clock) is { } loaded ? CheckedProject.Load(loaded) : null;

    /// <summary>
    /// Runs every stage that reports into the sink, to the lowering into LIR, and prints that it is clean when none
    /// refuses. The warnings print after it, as in a build.
    /// </summary>
    public static int? Check(Func<Rooted?> load, TextWriter output)
    {
        if (load() is not { Project: var project } rooted || rooted.Lowering() is null)
        {
            return null;
        }

        output.WriteLine($"ckc: {project.Project.Directory} is clean");
        return 0;
    }

    /// <summary>
    /// Prints the layout of every record, local and frame, then every byte the stack takes along its deepest call chain; or the layout of each
    /// one in <paramref name="subjects"/>, a name or a place, as `Main.ck:3:8`, which names the record, data type or function a name written there refers to, or else the one declared around it, as <paramref name="render"/> writes them: <see cref="MemoryTable"/> for people, <see cref="MemoryLines"/> for the compiler tests.
    /// </summary>
    public static int? Memory(Func<Rooted?> load, IReadOnlyList<string> subjects, Func<IReadOnlyList<MemoryMap>, bool, IEnumerable<string>> render, TextWriter output)
    {
        if (load() is not { Project: var project, Root: var root } rooted)
        {
            return null;
        }

        if (rooted.Lowering() is not { } lowering)
        {
            return null;
        }

        IReadOnlyList<string?> wanted = subjects.Count == 0 ? [null] : [.. subjects];
        var maps = new List<MemoryMap>();
        foreach (var subject in wanted)
        {
            if (Subject(project, lowering, root, subject) is not { } map)
            {
                return null;
            }

            maps.Add(map);
        }

        foreach (var line in render(maps, subjects.Count == 0))
        {
            output.WriteLine(line);
        }

        return 0;
    }

    /// <summary>
    /// The memory of <paramref name="subject"/>: every entry when it is null, what it names when it is a place, as
    /// `Main.ck:3:8`, as <see cref="CheckedProject.MemoryAt"/> finds it, and else the entries named so. Null when it lays
    /// out nothing, the refusal in the project's sink.
    /// </summary>
    private static MemoryMap? Subject(CheckedProject project, Lowering lowering, HirFn root, string? subject)
    {
        if (subject is null)
        {
            return project.Memory(lowering, root, null);
        }

        if (PlaceSubject.Parse(subject) is { } place)
        {
            var declared = project.MemoryAt(lowering, root, place.File, place.Line, place.Column);
            return Found(project, declared, $"lays out no record, data type or function at {subject}");
        }

        var named = project.Memory(lowering, root, subject);
        return Found(project, named, $"declares no record or local named `{subject}`");
    }

    /// <summary><paramref name="map"/> when it holds an entry; else null, its refusal, that the project <paramref name="missing"/>, reported.</summary>
    private static MemoryMap? Found(CheckedProject project, MemoryMap? map, string missing)
    {
        if (map is null)
        {
            return null;
        }

        if (map.Entries.Count == 0)
        {
            project.Sink.Report($"{project.Project.Directory} {missing}", ErrorCodes.SubjectNotFound);
            return null;
        }

        return map;
    }

    /// <summary>
    /// Prints the assembly `build` links, exactly as the emitter wrote it, or only the text of the function
    /// <paramref name="subject"/> names: by its name, or by a place, as `Main.ck:3:8`, as
    /// <see cref="CheckedProject.AssemblyAt"/> finds it.
    /// </summary>
    public static int? Assembly(Func<Rooted?> load, string? subject, TextWriter output)
    {
        if (load() is not { Project: var project, Root: var root } rooted)
        {
            return null;
        }

        if (rooted.Lowering() is not { } lowering)
        {
            return null;
        }

        if (AssemblyOf(project, lowering, root, subject) is not { } assembly)
        {
            return null;
        }

        output.Write(assembly);
        return 0;
    }

    /// <summary>
    /// The assembly of <paramref name="subject"/>: the whole program's when it is null, the text of the function a place
    /// names when it is one, as `Main.ck:3:8`, and else of each function named so. Null when the binary holds no code
    /// for it, the refusal in the project's sink.
    /// </summary>
    private static string? AssemblyOf(CheckedProject project, Lowering lowering, HirFn root, string? subject)
    {
        if (subject is null)
        {
            return Compilation.Assembly(project, lowering, root, null);
        }

        if (PlaceSubject.Parse(subject) is not { } place)
        {
            return Compilation.Assembly(project, lowering, root, subject);
        }

        if (Compilation.EmitAssembly(project, lowering.Lir, root) is not { } assembly)
        {
            return null;
        }

        var code = project.AssemblyAt(lowering, assembly, place.File, place.Line, place.Column);
        if (code.Missing is { } missing)
        {
            project.Sink.Report($"{project.Project.Directory} at {subject}: {missing}", ErrorCodes.FunctionNotFound);
            return null;
        }

        return code.Text;
    }

    /// <summary>Prints one line per claim a check of the program makes, in each function's source order: proven, failing and answered without a check, or checked at run time.</summary>
    public static int? Flow(Func<Rooted?> load, TextWriter output)
    {
        if (load() is not { Project: var project } || Compilation.Flow(project) is not { } lines)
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
    private static int? Hold(Invocation here, string directory, string stdlib, ErrorSink sink)
    {
        if (here.Compiled(stdlib, sink, PhaseClock.Unmeasured) is not { } loaded)
        {
            return null;
        }

        if (Project.Load(directory, here.Here, loaded, sink, PhaseClock.Unmeasured) is not { } project)
        {
            return null;
        }

        var broken = Invariants.Broken(project);
        foreach (var rule in broken)
        {
            foreach (var violation in rule.Violations)
            {
                here.Output.WriteLine($"invariants: {rule.Invariant}: {violation}");
            }
        }

        here.Output.WriteLine(broken.Count == 0 ? $"invariants: {directory} holds them all" : $"invariants: {directory} breaks {broken.Count}");
        return broken.Count == 0 ? 0 : BrokenStatus;
    }

    /// <summary>
    /// Prints what every name of the project's files resolved to, one line per name in source order, then every name the
    /// resolver refused in the program; it needs a parse alone. Over a refused stdlib no program is read, so it
    /// prints nothing, and the verb's guard prints the stdlib's refusals.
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
    public static int? Binary(Func<Rooted?> load, Toolchain toolchain, TextWriter output)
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
    public static string? Built(Func<Rooted?> load, Toolchain toolchain)
    {
        if (load() is not { Project: var project, Root: var root } rooted)
        {
            return null;
        }

        if (rooted.Lowering() is not { } lowering)
        {
            return null;
        }

        var binary = Path.Combine(toolchain.Scratch, project.Project.Name);
        return Compilation.Link(project, lowering.Lir, root, toolchain, binary) ? binary : null;
    }

    /// <summary>
    /// Builds the program and serves its web actors over HTTP through <see cref="WebHost"/>, on the port its config
    /// writes, until the user stops it; then closes its transport and answers its status once it ends.
    /// </summary>
    private static int? Serve(Options options, Invocation here, ErrorSink sink)
    {
        var rooted = Disk(here, options.Paths[0], options.Stdlib, sink, PhaseClock.Unmeasured)();
        if (Port(rooted, sink) is not { } port)
        {
            return null;
        }

        if (Toolchain.Open(CrtSource, sink, PhaseClock.Unmeasured) is not { } opened)
        {
            return null;
        }

        using var toolchain = opened;
        if (Built(() => rooted, toolchain) is not { } binary)
        {
            return null;
        }

        using var host = Hosted(binary, port, sink);
        if (host is null)
        {
            return null;
        }

        here.Errors.WriteLine($"ckc serve: listening on {WebHost.Address(port)}; Ctrl-C stops it");
        Console.CancelKeyPress += (_, stop) =>
        {
            stop.Cancel = true;
            host.Stop();
        };
        host.Serve();
        return host.Close();
    }

    /// <summary>The port the config of <paramref name="rooted"/> writes; null when it does not load or writes none, why in <paramref name="sink"/>.</summary>
    public static int? Port(Rooted? rooted, ErrorSink sink)
    {
        if (rooted is not { Project: var project })
        {
            return null;
        }

        if (project.Port is not { } port)
        {
            sink.Report($"{project.Project.Directory} writes no `port` in its config, so no host listens for its web actors", ErrorCodes.ServesNoPort);
            return null;
        }

        return port;
    }

    /// <summary>The host of <paramref name="binary"/> on <paramref name="port"/>; null when it does not start, why in <paramref name="sink"/>.</summary>
    public static WebHost? Hosted(string binary, int port, ErrorSink sink)
    {
        var host = WebHost.Start(binary, port, out var error);
        if (host is null)
        {
            sink.Report(error, ErrorCodes.HostNotStarted);
        }

        return host;
    }

    /// <summary>
    /// Builds the program into the toolchain's scratch directory and runs the binary through <paramref name="execute"/>,
    /// which answers its status, or null when it did not start. Answers the program's status, or null when the build
    /// fails or the program does not start, why in the sink, and the report line, which the caller prints after the
    /// sink.
    /// </summary>
    public static (int? Status, string Report, TimeSpan? Ran) Run(Func<Rooted?> load, Toolchain toolchain, Func<string, int?> execute, PhaseClock clock)
    {
        var (binary, built) = clock.Timed(() => Built(load, toolchain));
        if (binary is null)
        {
            return (null, RunReport.BuildFailed(built), null);
        }

        var (ran, runTime) = clock.Timed(() => execute(binary));
        if (ran is not { } status)
        {
            return (null, RunReport.NotStarted(built), null);
        }

        return (status, RunReport.Ran(built, runTime, status), runTime);
    }

    /// <summary>The tree of one file, a config file or a program, or null when it is refused into <paramref name="sink"/>.</summary>
    public static Node? Parsed(Stdlib stdlib, SourceText file, ErrorSink sink) =>
        Project.IsConfig(file.Path) ? stdlib.ParseConfig(file, sink) : stdlib.Parse(file, sink);

    private static int? Build(Options options, TimeSpan startup, Invocation here, ErrorSink sink)
    {
        var clock = new PhaseClock(TimeProvider.System);
        var directory = options.Paths[0];
        Func<ErrorSink, PhaseClock, Func<Rooted?>> loader = (loadSink, loadClock) => Disk(here, directory, options.Stdlib, loadSink, loadClock);
        if (loader(sink, clock)() is not { Project: var project, Root: var root })
        {
            return null;
        }

        if (Toolchain.Open(CrtSource, sink, clock) is not { } toolchain)
        {
            return null;
        }

        using (toolchain)
        {
            var binary = here.Read(options.Output ?? project.Project.Name);
            if (!Compilation.Build(project, root, toolchain, binary))
            {
                return null;
            }
        }

        if (options.Verbose)
        {
            here.Errors.WriteLine(PhaseReport.Table(startup, clock.Phases, Warm(loader).Phases, null));
        }

        return 0;
    }

    /// <summary>
    /// Compiles the program once more into a toolchain of its own, in the same process, so every method the first
    /// compile ran is already compiled. <paramref name="loader"/> is how the verb loaded its project the first time. The
    /// compile has a sink of its own: whatever it reports, the first compile reported already.
    /// </summary>
    private static PhaseClock Warm(Func<ErrorSink, PhaseClock, Func<Rooted?>> loader)
    {
        var clock = new PhaseClock(TimeProvider.System);
        var sink = new ErrorSink(new SourceMap());
        if (Toolchain.Open(CrtSource, sink, clock) is not { } opened)
        {
            return clock;
        }

        using var toolchain = opened;
        Built(loader(sink, clock), toolchain);
        return clock;
    }

    /// <summary>
    /// Builds and runs the program, then reports on stderr, after what the sink holds. Exits with the program's status,
    /// or 1 when the build fails. A `.cktest` file is split into its pages in memory first.
    /// </summary>
    private static int Run(Options options, TimeSpan startup, Invocation here)
    {
        string? report = null;
        TimeSpan? ranFor = null;
        PhaseClock? warm = null;
        var clock = new PhaseClock(TimeProvider.System);
        var status = Guard(options, here, sink =>
        {
            var path = options.Paths[0];
            var (test, setup) = clock.Timed(() => ReadTest(here, path));
            Func<ErrorSink, PhaseClock, Func<Rooted?>> loader = (loadSink, loadClock) => Loader(here, path, test, options.Stdlib, loadSink, loadClock);
            if (Toolchain.Open(CrtSource, sink, clock) is not { } opened)
            {
                return null;
            }

            using var toolchain = opened;
            (var ran, report, ranFor) = Run(loader(sink, clock), toolchain, binary => Toolchain.Execute(binary, sink), clock);
            report = test is null ? report : RunReport.Framed(report, setup);
            if (options.Verbose && ranFor is not null)
            {
                warm = Warm(loader);
            }

            return ran;
        });
        if (report is not null)
        {
            here.Errors.WriteLine(report);
        }

        if (warm is not null)
        {
            here.Errors.WriteLine(PhaseReport.Table(startup, clock.Phases, warm.Phases, ranFor));
        }

        return status;
    }

    /// <summary>
    /// A stdlib unit's tree is the one the stdlib was loaded with; a config file is read as one, and any other file as
    /// a program.
    /// </summary>
    private static int? RoundTrips(Invocation here, string path, string stdlib, ErrorSink sink)
    {
        if (here.Parsed(stdlib, sink, PhaseClock.Unmeasured) is not { } loaded)
        {
            return null;
        }

        var read = here.Read(path);
        var unit = loaded.Units.FirstOrDefault(unit => here.Read(unit.File.Path) == read);
        if ((unit ?? Parsed(loaded, sink.Map.Add(path, File.ReadAllText(read)), sink)) is not { } tree)
        {
            return null;
        }

        if (Verified(tree, sink) is null)
        {
            return null;
        }

        here.Output.WriteLine($"roundtrip: {path} is exact");
        return 0;
    }

    /// <summary>0 when <paramref name="tree"/> prints back to its exact bytes, else null, the failure reported into <paramref name="sink"/>.</summary>
    public static int? Verified(Node tree, ErrorSink sink)
    {
        if (RoundTrip.Verify(tree) is not { } failure)
        {
            return 0;
        }

        sink.Report(failure, ErrorCodes.RoundTripBroken);
        return null;
    }

    /// <summary>The compiler test at <paramref name="path"/>, read where <paramref name="here"/> says, split into its pages in memory, or null for a project directory.</summary>
    private static CkTest? ReadTest(Invocation here, string path)
    {
        var read = here.Read(path);
        if (!CkTest.Is(read))
        {
            return null;
        }

        return CkTest.Read(read, CkTest.NameOf(path));
    }

    /// <summary>The project at <paramref name="path"/>, read where <paramref name="here"/> says: a compiler test's pages, or the directory.</summary>
    private static Func<Rooted?> Loader(Invocation here, string path, string stdlib, ErrorSink sink, PhaseClock clock) =>
        Loader(here, path, ReadTest(here, path), stdlib, sink, clock);

    /// <summary>The project at <paramref name="path"/>: <paramref name="test"/>'s pages when it is a compiler test, else the directory.</summary>
    private static Func<Rooted?> Loader(Invocation here, string path, CkTest? test, string stdlib, ErrorSink sink, PhaseClock clock)
    {
        if (test is null)
        {
            return Disk(here, path, stdlib, sink, clock);
        }

        return InMemory(here, test, stdlib, sink, clock);
    }

    /// <summary>The project in <paramref name="directory"/>, parsed with its HIR, against the stdlib in <paramref name="stdlib"/>.</summary>
    private static Project? Parsed(Invocation here, string directory, string stdlib, ErrorSink sink)
    {
        if (here.Compiled(stdlib, sink, PhaseClock.Unmeasured) is not { } loaded)
        {
            return null;
        }

        return Project.Load(directory, here.Here, loaded, sink, PhaseClock.Unmeasured);
    }

    /// <summary>The project in <paramref name="directory"/> against the stdlib in <paramref name="stdlib"/>, loaded when called, started at `main`.</summary>
    private static Func<Rooted?> Disk(Invocation here, string directory, string stdlib, ErrorSink sink, PhaseClock clock) => () =>
    {
        if (here.Compiled(stdlib, sink, clock) is not { } loaded)
        {
            return null;
        }

        return Rooted.Load(directory, here.Here, loaded, sink, clock);
    };

    /// <summary>The compiler test's project against the stdlib in <paramref name="stdlib"/>, loaded when called, started at its test.</summary>
    private static Func<Rooted?> InMemory(Invocation here, CkTest test, string stdlib, ErrorSink sink, PhaseClock clock) => () =>
    {
        if (here.Parsed(stdlib, sink, clock) is not { } loaded)
        {
            return null;
        }

        if (test.Over(loaded, sink) is not { } over)
        {
            return null;
        }

        if (here.Compiled(over, sink, clock) is not { } compiled)
        {
            return null;
        }

        return Checked(test.Project(sink.Map), compiled, sink, clock) is { } project ? test.Started(project, sink) : null;
    };
}
