using System.Diagnostics;
using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Parser;

namespace CkLang.CLI;

/// <summary>
/// The verbs, by name. Each returns the process exit status. A verb that compiles takes its project as a loader, so a
/// project on disk and a compiler test in memory go through the same verb.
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

    /// <summary>The status of `invariants` when a project breaks one.</summary>
    public const int BrokenStatus = 3;

    private const string CrtFile = "ck_start.s";

    public static IReadOnlyDictionary<string, Func<Options, int>> ByName { get; } =
        new Dictionary<string, Func<Options, int>>(StringComparer.Ordinal)
        {
            [CheckVerb] = options => options.Paths.Select(path => Failures.Guard(options, () => Check(Disk(path, options.Stdlib), Console.Out))).Max(),
            [BuildVerb] = options => Failures.Guard(options, () => Build(options.Paths[0], options.Stdlib, options.Output)),
            [RunVerb] = Run,
            [MemoryVerb] = options => Failures.Guard(options,
                () => Memory(Disk(options.Paths[0], options.Stdlib), options.Paths.Skip(1).ToList(), Console.Out)),
            [HirVerb] = options => Failures.Guard(options, () =>
            {
                Func<Project> load = () => Project.Load(options.Paths[0], Stdlib.Load(options.Stdlib));
                return options.Symbols ? Symbols(load, Console.Out) : Hir(load, options.Spans, Console.Out);
            }),
            [RoundTripVerb] = options => options.Paths.Select(path => Failures.Guard(options, () => RoundTrips(path, options.Stdlib))).Max(),
            [TestVerb] = Tests.Run,
            [FlowVerb] = options => Failures.Guard(options, () => Flow(Loader(options.Paths[0], ReadTest(options.Paths[0]), options.Stdlib), Console.Out)),
            [InvariantsVerb] = options => options.Paths.Select(path => Failures.Guard(options, () => Hold(path, options.Stdlib, Console.Out))).Max(),
        };

    /// <summary>The crt, which ships beside ckc.</summary>
    public static string CrtSource => Path.Combine(AppContext.BaseDirectory, CrtFile);

    public static int Refuse(string error)
    {
        Console.Error.WriteLine($"ckc: {error}\n\n{Options.Usage}");
        return UsageStatus;
    }

    /// <summary>The project in <paramref name="project"/>, parsed against <paramref name="stdlib"/> and checked.</summary>
    private static CheckedProject Checked(SourceTree project, Stdlib stdlib) => CheckedProject.Load(Project.Load(project, stdlib), stdlib);

    public static int Check(Func<CheckedProject> load, TextWriter output)
    {
        output.WriteLine($"ckc: {load().Project.Directory} is clean");
        return 0;
    }

    /// <summary>Prints the layout of every record and local, or of each one in <paramref name="subjects"/>.</summary>
    public static int Memory(Func<CheckedProject> load, IReadOnlyList<string> subjects, TextWriter output)
    {
        var project = load();
        IReadOnlyList<string?> wanted = subjects.Count == 0 ? [null] : [.. subjects];
        foreach (var subject in wanted)
        {
            var lines = project.Memory(subject);
            if (lines.Count == 0)
            {
                throw new CompilerException($"{project.Project.Directory} declares no record or local named `{subject}`");
            }

            foreach (var line in lines)
            {
                output.WriteLine(line);
            }
        }

        return 0;
    }

    /// <summary>Prints one line per claim a check of the program makes, in each function's source order: proven, or checked at run time.</summary>
    public static int Flow(Func<CheckedProject> load, TextWriter output)
    {
        foreach (var line in Compilation.Flow(load()))
        {
            output.WriteLine(line);
        }

        return 0;
    }

    /// <summary>
    /// Prints the HIR of the project's files, one line per module header and per item, each node marked with its span
    /// when <paramref name="spans"/>; it needs a parse alone.
    /// </summary>
    public static int Hir(Func<Project> load, bool spans, TextWriter output)
    {
        foreach (var line in HirPrinter.Lines(load().Hir, spans))
        {
            output.WriteLine(line);
        }

        return 0;
    }

    /// <summary>
    /// Holds the project in <paramref name="directory"/> to the one set <see cref="Invariants"/> holds every compiler test
    /// to; prints every violation, and answers <see cref="BrokenStatus"/> when there is one. Every invariant's violations
    /// print before what the invariants threw is rethrown, every throw at once, so a throw hides no violation and no other
    /// throw.
    /// </summary>
    private static int Hold(string directory, string stdlib, TextWriter output)
    {
        var loaded = Stdlib.Load(stdlib);
        var held = Invariants.Hold(Project.Load(directory, loaded), loaded);
        foreach (var rule in held)
        {
            foreach (var violation in rule.Violations)
            {
                output.WriteLine($"invariants: {rule.Invariant}: {violation}");
            }
        }

        Invariants.Rethrow(held);
        var broken = held.Count(rule => rule.Violations.Count > 0);
        output.WriteLine(broken == 0 ? $"invariants: {directory} holds them all" : $"invariants: {directory} breaks {broken}");
        return broken == 0 ? 0 : BrokenStatus;
    }

    /// <summary>
    /// Prints what every name of the project's files resolved to, one line per name in source order, then every name the
    /// resolver refused, the stdlib's included; it needs a parse alone.
    /// </summary>
    public static int Symbols(Func<Project> load, TextWriter output)
    {
        var project = load();
        foreach (var line in SymbolPrinter.Lines(project.Hir))
        {
            output.WriteLine(line);
        }

        foreach (var refusal in project.Refusals)
        {
            output.WriteLine(SymbolPrinter.Refusal(refusal));
        }

        return 0;
    }

    /// <summary>
    /// Builds the program into the toolchain's scratch directory and runs it. Answers the program's status, or 1 when
    /// the build fails, and the report line. A <paramref name="silent"/> run drops the program's output.
    /// </summary>
    public static (int Status, string Report) Run(bool verbose, TextWriter errors, Func<CheckedProject> load, Toolchain toolchain, bool silent)
    {
        var clock = Stopwatch.StartNew();
        var built = TimeSpan.Zero;
        var report = string.Empty;
        var status = Failures.Guard(verbose, errors,
            () =>
            {
                var project = load();
                var binary = Path.Combine(toolchain.Scratch, ProjectName(project.Project.Directory));
                Compilation.Build(project, toolchain, binary);
                built = clock.Elapsed;
                clock.Restart();
                var ran = Toolchain.Execute(binary, silent);
                report = RunReport.Ran(built, clock.Elapsed, ran);
                return ran;
            },
            () => report = built == TimeSpan.Zero ? RunReport.BuildFailed(clock.Elapsed) : RunReport.NotStarted(built));
        return (status, report);
    }

    /// <summary>The failure of one file's round trip, or null when its tree prints back to its exact bytes.</summary>
    public static string? RoundTripFailure(Stdlib stdlib, SourceText file) =>
        RoundTrip.Verify(Project.IsConfig(file.Path) ? stdlib.ParseConfig(file) : stdlib.Parse(file));

    private static int Build(string directory, string stdlib, string? output)
    {
        var project = Disk(directory, stdlib)();
        using var toolchain = Toolchain.Open(CrtSource);
        Compilation.Build(project, toolchain, output ?? ProjectName(directory));
        return 0;
    }

    /// <summary>
    /// Builds and runs the program, then reports on stderr. Exits with the program's status, or 1 when the build fails.
    /// A `.cktest` file is split into its pages in memory first.
    /// </summary>
    private static int Run(Options options) => Failures.Guard(options, () =>
    {
        var clock = Stopwatch.StartNew();
        var path = options.Paths[0];
        var test = ReadTest(path);
        var setup = clock.Elapsed;
        using var toolchain = Toolchain.Open(CrtSource);
        var (status, report) = Run(options.Verbose, Console.Error, Loader(path, test, options.Stdlib), toolchain, silent: false);
        Console.Error.WriteLine(test is null ? report : RunReport.Framed(report, setup));
        return status;
    });

    /// <summary>
    /// A stdlib unit's tree is the one the stdlib was loaded with; a config file is read as one, and any other file as
    /// a program.
    /// </summary>
    private static int RoundTrips(string path, string stdlib)
    {
        var loaded = Stdlib.Load(stdlib);
        var unit = loaded.Units.FirstOrDefault(unit => Path.GetFullPath(unit.File.Path) == Path.GetFullPath(path));
        var failure = unit is null ? RoundTripFailure(loaded, SourceText.Load(path)) : RoundTrip.Verify(unit);
        Console.WriteLine(failure ?? $"roundtrip: {path} is exact");
        return failure is null ? 0 : 1;
    }

    /// <summary>The compiler test at <paramref name="path"/>, split into its pages in memory, or null for a project directory.</summary>
    private static CkTest? ReadTest(string path) => CkTest.Is(path) ? CkTest.Read(path, CkTest.NameOf(path)) : null;

    /// <summary>The project at <paramref name="path"/>: <paramref name="test"/>'s pages when it is a compiler test, else the directory.</summary>
    private static Func<CheckedProject> Loader(string path, CkTest? test, string stdlib) => test is null ? Disk(path, stdlib) : InMemory(test, stdlib);

    /// <summary>The project in <paramref name="directory"/> against the stdlib in <paramref name="stdlib"/>, loaded when called.</summary>
    private static Func<CheckedProject> Disk(string directory, string stdlib) => () =>
    {
        var loaded = Stdlib.Load(stdlib);
        return CheckedProject.Load(Project.Load(directory, loaded), loaded);
    };

    /// <summary>The compiler test's project against the stdlib in <paramref name="stdlib"/>, loaded when called.</summary>
    private static Func<CheckedProject> InMemory(CkTest test, string stdlib) => () => Checked(test.Project, test.Over(Stdlib.Load(stdlib)));

    private static string ProjectName(string directory) =>
        Path.GetFileName(Path.TrimEndingDirectorySeparator(Path.GetFullPath(directory)));
}
