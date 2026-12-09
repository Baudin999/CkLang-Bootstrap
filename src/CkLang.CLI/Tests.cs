using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// `ckc test`: runs every test given, in one process. A project directory's tests are its `test fn`s, each the root of
/// a run of its own, as <see cref="ProjectTests"/> runs them. A `.cktest` file is a compiler test held to its
/// expectations, the run of its one `test fn` among them, and a directory that is no project holds compiler tests. The
/// tests run on one worker per CPU the process may use. The stdlib is read, parsed and compiled once, and every test
/// compiles over it, but a test whose `/stdlib/` pages replace units, which compiles that stdlib for itself. Each
/// worker assembles the crt once, and writes a binary only to its own toolchain's scratch directory, so no two workers
/// share a file; they share the one source map the stdlib's places are in. Prints, in the order given, the warnings of
/// each project's compile on stderr, as every verb prints its warnings, and `ok` or `FAIL` per test; then `tests: N
/// passed, M failed`. A warning fails no test: a compiler test holds its own warnings to its `# warnings` lines. Exits 1
/// when any test fails. With `--times`, each test given runs on a clock of its own, and the lines of
/// <see cref="PhaseReport.Many"/> and <see cref="PhaseReport.Phases"/> print on stdout before the summary: what came
/// before the first test, the slowest tests given, and each phase summed over every test given.
/// </summary>
public static class Tests
{
    private const string Pass = "ok    ";
    private const string Fail = "FAIL  ";
    private const string Detail = "      ";
    private const string Nouns = "tests given";
    private const string SetupLabel = "the stdlib and the crt";

    /// <summary>One test given: a project's directory, or a compiler test by file and name.</summary>
    private abstract record Given
    {
        /// <summary>What the test given is called where its time is reported.</summary>
        public abstract string Label { get; }

        /// <summary>
        /// Its run against <paramref name="worker"/>'s stdlib and toolchain, each phase of it a phase of
        /// <paramref name="clock"/>: its warnings and each of its tests, with why each failed, empty when it passed.
        /// </summary>
        public abstract TestsRun Run(Worker worker, string? binaries, PhaseClock clock);
    }

    /// <summary>
    /// A project's directory, read from <c>Here</c> when it is relative, whose `test fn`s run as
    /// <see cref="ProjectTests"/> runs them, main linked under <c>binaries</c> when given.
    /// </summary>
    private sealed record GivenProject(string Directory, Invocation Here) : Given
    {
        public override string Label => Directory;

        public override TestsRun Run(Worker worker, string? binaries, PhaseClock clock) =>
            new ProjectTests(Directory, Here, worker.Stdlib, worker.Toolchain, binaries, clock).Run();
    }

    /// <summary>A compiler test, by its file and its name, held to its expectations.</summary>
    private sealed record GivenTest(string File, string Name) : Given
    {
        public override string Label => Name;

        public override TestsRun Run(Worker worker, string? binaries, PhaseClock clock)
        {
            var failures = new TestRun(CkTest.Read(File, Name), worker.Stdlib, worker.Toolchain, clock).Failed();
            return new TestsRun(string.Empty, [new TestResult(Name, failures)]);
        }
    }

    /// <summary>What one worker compiles against: the stdlib every worker shares, and its own toolchain.</summary>
    private sealed record Worker(CompiledStdlib Stdlib, Toolchain Toolchain);

    /// <summary>
    /// Runs the tests <paramref name="options"/> gives, each path read where <paramref name="here"/> says, and prints to
    /// its writers; <paramref name="startup"/> is how long the process took to reach Main.
    /// </summary>
    public static int Run(Options options, TimeSpan startup, Invocation here)
    {
        var given = new List<Given>();
        foreach (var path in options.Paths)
        {
            var read = here.Read(path);
            if (Directory.Exists(read) && Project.IsProject(read))
            {
                given.Add(new GivenProject(path, here));
            }
            else if (Directory.Exists(read))
            {
                given.AddRange(CkTest.Under(read).Select(test => new GivenTest(test.File, test.Name)));
            }
            else if (CkTest.Is(read))
            {
                given.Add(new GivenTest(read, CkTest.NameOf(path)));
            }
            else
            {
                return Verbs.Refuse(here, $"{path} is neither a directory nor a .cktest file");
            }
        }

        var sink = here.Sink();
        return Failures.Guard(options.Verbose, here.Errors, sink, () =>
        {
            if (given.Count == 0)
            {
                sink.Report($"no project and no .cktest file under {string.Join(", ", options.Paths)}", ErrorCodes.TestsNotFound);
                return null;
            }

            var setup = PhaseClock.For(options.Times);
            var (first, opened) = setup.Timed(() => Opened(here, options.Stdlib, sink, setup));
            if (first is null)
            {
                return null;
            }

            string? binaries = null;
            if (options.Output is { } output)
            {
                binaries = here.Read(output);
            }

            // A project compiles a whole program and runs each of its tests, the longest items a run holds, so each
            // starts before every compiler test and none trails the rest.
            var runs = Pool<Given, Timed<TestsRun>>.Started(given, item => item is GivenProject,
                number => Working(number, first, binaries, options.Times));
            var (ran, pooled) = setup.Timed(() => Reported(runs, here));
            var tests = ran.SelectMany(each => each.Result.Tests).ToList();
            var failed = tests.Count(test => test.Failures.Count > 0);
            var passed = tests.Count - failed;
            if (options.Times)
            {
                PrintTimes(startup, new TimedItem(SetupLabel, opened, setup.Phases), pooled, ran, here);
            }

            here.Output.WriteLine($"tests: {passed} passed, {failed} failed");
            return failed == 0 ? 0 : 1;
        });
    }

    /// <summary>
    /// Prints where the time went: <paramref name="startup"/> and <paramref name="setup"/> before the first test
    /// given, <paramref name="pooled"/> from the first to the last, the slowest of <paramref name="ran"/> and each
    /// phase summed over them all.
    /// </summary>
    private static void PrintTimes(TimeSpan startup, TimedItem setup, TimeSpan pooled, IReadOnlyList<Timed<TestsRun>> ran, Invocation here)
    {
        var timed = ran.Select(each => each.Time).ToList();
        var workers = Pool<Given, Timed<TestsRun>>.Workers(ran.Count);
        IReadOnlyList<string> report =
        [
            .. PhaseReport.Many(Verbs.TestVerb, Nouns, startup, setup, pooled, workers, timed),
            .. PhaseReport.Phases(Verbs.TestVerb, Nouns, timed),
        ];
        foreach (var line in report)
        {
            here.Output.WriteLine(line);
        }
    }

    /// <summary>
    /// Each of <paramref name="runs"/>, in the order given, once it completes, its warnings and each of its tests
    /// printed as it comes.
    /// </summary>
    private static IReadOnlyList<Timed<TestsRun>> Reported(IReadOnlyList<Task<Timed<TestsRun>>> runs, Invocation here)
    {
        var ran = new List<Timed<TestsRun>>();
        foreach (var pending in runs)
        {
            var run = pending.GetAwaiter().GetResult();
            here.Errors.Write(run.Result.Warnings);
            foreach (var test in run.Result.Tests)
            {
                Report(test, here);
            }

            ran.Add(run);
        }

        return ran;
    }

    /// <summary>
    /// A worker over the stdlib in <paramref name="directory"/>, compiled as <paramref name="here"/> says, into the map
    /// of <paramref name="sink"/> unless a batch compiled it already, which every worker then shares, each step a phase
    /// of <paramref name="clock"/>; null when the stdlib is refused or the crt does not assemble, and why is in the
    /// sink.
    /// </summary>
    private static Worker? Opened(Invocation here, string directory, ErrorSink sink, PhaseClock clock)
    {
        if (here.Compiled(directory, sink, clock) is not { } stdlib)
        {
            return null;
        }

        if (Toolchain.Open(Verbs.CrtSource, sink, clock) is not { } toolchain)
        {
            return null;
        }

        return new Worker(stdlib, toolchain);
    }

    /// <summary>
    /// The worker numbered <paramref name="number"/>: <paramref name="first"/>, opened by the caller, or another over its
    /// stdlib with a toolchain of its own, which runs each test it takes, a project's main linked under
    /// <paramref name="binaries"/> when given, each on a clock of its own that records its phases when
    /// <paramref name="measures"/>, and closes its toolchain once none is left. Null when the crt does not assemble
    /// again: the first worker assembled the same crt, so the others run every test.
    /// </summary>
    private static PoolWorker<Given, Timed<TestsRun>>? Working(int number, Worker first, string? binaries,
        bool measures)
    {
        var worker = number == 0 ? first : Reopened(first.Stdlib);
        if (worker is null)
        {
            return null;
        }

        return new PoolWorker<Given, Timed<TestsRun>>(given => Measured(given, worker, binaries, measures), worker.Toolchain);
    }

    /// <summary>
    /// <paramref name="given"/>, run on <paramref name="worker"/> on a clock of its own, which records its phases when
    /// <paramref name="measures"/>.
    /// </summary>
    private static Timed<TestsRun> Measured(Given given, Worker worker, string? binaries, bool measures)
    {
        var clock = PhaseClock.For(measures);
        var (run, took) = clock.Timed(() => given.Run(worker, binaries, clock));
        return new Timed<TestsRun>(run, new TimedItem(given.Label, took, clock.Phases));
    }

    /// <summary>
    /// Another worker over <paramref name="stdlib"/>, with a toolchain of its own; null when the crt cannot be
    /// assembled again, and why is no test's.
    /// </summary>
    private static Worker? Reopened(CompiledStdlib stdlib)
    {
        try
        {
            var sink = new ErrorSink(stdlib.Sink.Map);
            return Toolchain.Open(Verbs.CrtSource, sink, PhaseClock.Unmeasured) is { } toolchain ? new Worker(stdlib, toolchain) : null;
        }
        catch (IOException)
        {
            return null;
        }
    }

    /// <summary>Prints the test <paramref name="test"/>: `ok`, or `FAIL` with each of its failures.</summary>
    private static void Report(TestResult test, Invocation here)
    {
        if (test.Failures.Count == 0)
        {
            here.Output.WriteLine(Pass + test.Name);
            return;
        }

        foreach (var failure in test.Failures)
        {
            var lines = failure.Split('\n');
            here.Errors.WriteLine($"{Fail}{test.Name}: {lines[0]}");
            foreach (var line in lines.Skip(1))
            {
                here.Errors.WriteLine(Detail + line);
            }
        }
    }
}
