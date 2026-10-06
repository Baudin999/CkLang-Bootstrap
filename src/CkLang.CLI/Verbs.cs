using System.Diagnostics;
using CkLang.Compiler.Driver;
using CkLang.Compiler.Parser;

namespace CkLang.CLI;

/// <summary>The verbs, by name. Each returns the process exit status.</summary>
public static class Verbs
{
    /// <summary>The status of a wrong command line, apart from a program's own failures.</summary>
    public const int UsageStatus = 2;

    public const string CheckVerb = "check";
    public const string BuildVerb = "build";
    public const string RunVerb = "run";
    public const string OutcomeVerb = "outcome";
    public const string RoundTripVerb = "roundtrip";
    public const string MemoryVerb = "memory";

    private const string CrtFile = "ck_start.s";
    private const string RunScratchPrefix = "ckc-run-";

    public static IReadOnlyDictionary<string, Func<Options, int>> ByName { get; } =
        new Dictionary<string, Func<Options, int>>(StringComparer.Ordinal)
        {
            [CheckVerb] = options => options.Paths.Select(path => Failures.Guard(options, () => Check(path, options.Stdlib))).Max(),
            [BuildVerb] = options => Failures.Guard(options, () => Build(options.Paths[0], options.Stdlib, options.Output)),
            [RunVerb] = Run,
            [OutcomeVerb] = options => options.Paths.Select(path => Outcome(path, options.Stdlib)).Max(),
            [MemoryVerb] = options => Failures.Guard(options, () => Memory(options.Paths[0], options.Stdlib, options.Paths.Skip(1).ToList())),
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

    private static int Build(string directory, string stdlib, string? output)
    {
        Compilation.Build(directory, stdlib, CrtSource, output ?? ProjectName(directory));
        return 0;
    }

    /// <summary>Builds and runs the program, then reports on stderr. Exits with the program's status, or 1 when the build fails.</summary>
    private static int Run(Options options)
    {
        var clock = Stopwatch.StartNew();
        var built = TimeSpan.Zero;
        try
        {
            return WithBinary(options.Paths[0], options.Stdlib, binary =>
            {
                built = clock.Elapsed;
                clock.Restart();
                var status = Toolchain.Execute(binary);
                Console.Error.WriteLine(RunReport.Ran(built, clock.Elapsed, status));
                return status;
            });
        }
        catch (Exception error) when (Failures.IsReported(error))
        {
            Console.Error.WriteLine(Failures.Describe(error, options.Verbose));
            Console.Error.WriteLine(built == TimeSpan.Zero ? RunReport.BuildFailed(clock.Elapsed) : RunReport.NotStarted(built));
            return 1;
        }
    }

    private static int Outcome(string directory, string stdlib)
    {
        var name = ProjectName(directory);
        try
        {
            Console.WriteLine($"{name}\truns: {WithBinary(directory, stdlib, Toolchain.Execute)}");
            return 0;
        }
        catch (Exception error) when (Failures.IsReported(error))
        {
            Console.WriteLine($"{name}\tERROR\t{Failures.Describe(error, verbose: false)}");
            return 1;
        }
    }

    private static int RoundTrips(string path, string stdlib)
    {
        var file = Stdlib.Load(stdlib).Parse(path);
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
