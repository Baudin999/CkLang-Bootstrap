using System.Diagnostics;
using CkLang.Compiler.Driver;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.CLI;

/// <summary>The verbs, by name. Each returns the process exit status.</summary>
public static class Verbs
{
    /// <summary>The status of a wrong command line, apart from a program's own failures.</summary>
    public const int UsageStatus = 2;

    public const string CheckVerb = "check";
    public const string BuildVerb = "build";
    public const string RunVerb = "run";
    public const string RoundTripVerb = "roundtrip";
    public const string MemoryVerb = "memory";
    public const string FlowVerb = "flow";

    private const string CrtFile = "ck_start.s";
    private const string RunScratchPrefix = "ckc-run-";

    public static IReadOnlyDictionary<string, Func<Options, int>> ByName { get; } =
        new Dictionary<string, Func<Options, int>>(StringComparer.Ordinal)
        {
            [CheckVerb] = options => options.Paths.Select(path => Failures.Guard(options, () => Check(path, options.Stdlib))).Max(),
            [BuildVerb] = options => Failures.Guard(options, () => Build(options.Paths[0], options.Stdlib, options.Output)),
            [RunVerb] = Run,
            [MemoryVerb] = options => Failures.Guard(options, () => Memory(options.Paths[0], options.Stdlib, options.Paths.Skip(1).ToList())),
            [FlowVerb] = options => Failures.Guard(options, () => Flow(options.Paths[0], options.Stdlib)),
            [RoundTripVerb] = options => options.Paths.Select(path => Failures.Guard(options, () => RoundTrips(path, options.Stdlib))).Max(),
        };

    private static string CrtSource => Path.Combine(AppContext.BaseDirectory, CrtFile);

    public static int Refuse(string error)
    {
        Console.Error.WriteLine($"ckc: {error}\n\n{Options.Usage}");
        return UsageStatus;
    }

    private static int Check(string directory, string stdlib)
    {
        var project = Project.LoadChecked(directory, stdlib).Project;
        Console.WriteLine($"ckc: {project.Directory} is clean");
        return 0;
    }

    /// <summary>Prints the layout of every record and local, or of each one named after the project directory.</summary>
    private static int Memory(string directory, string stdlib, IReadOnlyList<string> subjects)
    {
        var project = Project.LoadChecked(directory, stdlib);
        IReadOnlyList<string?> wanted = subjects.Count == 0 ? [null] : [.. subjects];
        foreach (var subject in wanted)
        {
            var lines = project.Memory(subject);
            if (lines.Count == 0)
            {
                throw new CompilerException($"{directory} declares no record or local named `{subject}`");
            }

            foreach (var line in lines)
            {
                Console.WriteLine(line);
            }
        }

        return 0;
    }

    /// <summary>Prints how every call lowers, substituted, inlined or wrapped, and why, one line per call site.</summary>
    private static int Flow(string directory, string stdlib)
    {
        foreach (var line in Project.LoadChecked(directory, stdlib).Calls())
        {
            Console.WriteLine(line);
        }

        return 0;
    }

    private static int Build(string directory, string stdlib, string? output)
    {
        Compilation.Build(directory, stdlib, CrtSource, output ?? ProjectName(directory));
        return 0;
    }

    /// <summary>
    /// Builds and runs the program, then reports on stderr. Exits with the program's status, or 1 when the build fails.
    /// A `.cktest` file is unpacked to a scratch directory first, and the scratch directory is deleted after.
    /// </summary>
    private static int Run(Options options)
    {
        if (!CkTest.Is(options.Paths[0]))
        {
            var (status, report) = Run(options, options.Paths[0], options.Stdlib);
            Console.Error.WriteLine(report);
            return status;
        }

        var clock = Stopwatch.StartNew();
        var scratch = CkTest.Scratch();
        try
        {
            var (project, stdlib) = CkTest.Unpack(options.Paths[0], scratch, options.Stdlib);
            var setup = clock.Elapsed;
            var (status, report) = Run(options, project, stdlib);
            clock.Restart();
            Directory.Delete(scratch, recursive: true);
            Console.Error.WriteLine(RunReport.Framed(report, setup, clock.Elapsed));
            return status;
        }
        finally
        {
            if (Directory.Exists(scratch))
            {
                Directory.Delete(scratch, recursive: true);
            }
        }
    }

    /// <summary>The program's status, or 1 when the build fails, and the report line.</summary>
    private static (int Status, string Report) Run(Options options, string directory, string stdlib)
    {
        var clock = Stopwatch.StartNew();
        var built = TimeSpan.Zero;
        var report = string.Empty;
        var status = Failures.Guard(options,
            () => WithBinary(directory, stdlib, binary =>
            {
                built = clock.Elapsed;
                clock.Restart();
                var ran = Toolchain.Execute(binary);
                report = RunReport.Ran(built, clock.Elapsed, ran);
                return ran;
            }),
            () => report = built == TimeSpan.Zero ? RunReport.BuildFailed(clock.Elapsed) : RunReport.NotStarted(built));
        return (status, report);
    }

    /// <summary>
    /// A stdlib unit's tree is the one the stdlib was loaded with; a config file is read as one, and any other file as
    /// a program.
    /// </summary>
    private static int RoundTrips(string path, string stdlib)
    {
        var loaded = Stdlib.Load(stdlib);
        var file = loaded.Units.FirstOrDefault(unit => Path.GetFullPath(unit.File.Path) == Path.GetFullPath(path))
            ?? (Project.IsConfig(path) ? (Node)loaded.ParseConfig(path) : loaded.Parse(path));
        var failure = RoundTrip.Verify(file);
        Console.WriteLine(failure ?? $"roundtrip: {path} is exact");
        return failure is null ? 0 : 1;
    }

    private static int WithBinary(string directory, string stdlib, Func<string, int> use)
    {
        var scratch = Directory.CreateTempSubdirectory(RunScratchPrefix).FullName;
        try
        {
            var binary = Path.Combine(scratch, ProjectName(directory));
            Compilation.Build(directory, stdlib, CrtSource, binary);
            return use(binary);
        }
        finally
        {
            Directory.Delete(scratch, recursive: true);
        }
    }

    private static string ProjectName(string directory) =>
        Path.GetFileName(Path.TrimEndingDirectorySeparator(Path.GetFullPath(directory)));
}
