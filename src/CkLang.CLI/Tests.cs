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
/// when any test fails.
/// </summary>
public static class Tests
{
    private const string Pass = "ok    ";
    private const string Fail = "FAIL  ";
    private const string Detail = "      ";

    /// <summary>
    /// The stack of each worker's thread: what the main thread gets on Linux, so a deep program compiles on a worker
    /// as it does alone.
    /// </summary>
    private const int WorkerStack = 8 << 20;

    /// <summary>One test given: a project's directory, or a compiler test by file and name.</summary>
    private abstract record Given
    {
        /// <summary>What it came to, run against <paramref name="worker"/>'s stdlib and toolchain: its warnings and its results, with why each failed, empty when it passed.</summary>
        public abstract Tested Results(Worker worker, string? binaries);
    }

    /// <summary>A project's directory, whose `test fn`s run as <see cref="ProjectTests"/> runs them, main linked under <c>binaries</c> when given.</summary>
    private sealed record GivenProject(string Directory) : Given
    {
        public override Tested Results(Worker worker, string? binaries) =>
            new ProjectTests(Directory, worker.Stdlib, worker.Toolchain, binaries).Run();
    }

    /// <summary>A compiler test, by its file and its name, held to its expectations.</summary>
    private sealed record GivenTest(string File, string Name) : Given
    {
        public override Tested Results(Worker worker, string? binaries)
        {
            var failures = new TestRun(CkTest.Read(File, Name), worker.Stdlib, worker.Toolchain).Failed();
            return new Tested(string.Empty, [new TestResult(Name, failures)]);
        }
    }

    /// <summary>What one worker compiles against: the stdlib every worker shares, and its own toolchain.</summary>
    private sealed record Worker(CompiledStdlib Stdlib, Toolchain Toolchain);

    /// <summary>The tests given, which the workers take one at a time, and each one's results, in the order given.</summary>
    private sealed class Queue(IReadOnlyList<Given> given)
    {
        private int _taken = -1;

        public IReadOnlyList<Given> Given => given;

        public IReadOnlyList<TaskCompletionSource<Tested>> Results { get; } =
            [.. given.Select(_ => new TaskCompletionSource<Tested>())];

        /// <summary>The index of the next test no worker took, or null when none is left.</summary>
        public int? Take()
        {
            var index = Interlocked.Increment(ref _taken);
            if (index >= given.Count)
            {
                return null;
            }

            return index;
        }
    }

    public static int Run(Options options)
    {
        var given = new List<Given>();
        foreach (var path in options.Paths)
        {
            if (Directory.Exists(path) && Project.IsProject(path))
            {
                given.Add(new GivenProject(path));
            }
            else if (Directory.Exists(path))
            {
                given.AddRange(CkTest.Under(path).Select(test => new GivenTest(test.File, test.Name)));
            }
            else if (CkTest.Is(path))
            {
                given.Add(new GivenTest(path, CkTest.NameOf(path)));
            }
            else
            {
                return Verbs.Refuse($"{path} is neither a directory nor a .cktest file");
            }
        }

        var sink = new ErrorSink(new SourceMap());
        return Failures.Guard(options.Verbose, Console.Error, sink, () =>
        {
            if (given.Count == 0)
            {
                sink.Report($"no project and no .cktest file under {string.Join(", ", options.Paths)}", ErrorCodes.TestsNotFound);
                return null;
            }

            if (Opened(options.Stdlib, sink) is not { } first)
            {
                return null;
            }

            var queue = Started(given, first, options.Output);
            var passed = 0;
            var failed = 0;
            foreach (var result in queue.Results)
            {
                var done = result.Task.GetAwaiter().GetResult();
                Console.Error.Write(done.Warnings);
                foreach (var tested in done.Results)
                {
                    if (Report(tested))
                    {
                        passed++;
                        continue;
                    }

                    failed++;
                }
            }

            Console.WriteLine($"tests: {passed} passed, {failed} failed");
            return failed == 0 ? 0 : 1;
        });
    }

    /// <summary>
    /// A worker over the stdlib in <paramref name="directory"/>, read and compiled into the map of
    /// <paramref name="sink"/>, which every worker then shares; null when the stdlib is refused or the crt does not
    /// assemble, and why is in the sink.
    /// </summary>
    private static Worker? Opened(string directory, ErrorSink sink)
    {
        if (CompiledStdlib.Load(directory, sink, PhaseClock.Unmeasured) is not { } stdlib)
        {
            return null;
        }

        if (Toolchain.Open(Verbs.CrtSource, sink, PhaseClock.Unmeasured) is not { } toolchain)
        {
            return null;
        }

        return new Worker(stdlib, toolchain);
    }

    /// <summary>
    /// Starts the workers: <paramref name="first"/>, opened by the caller, and one more per further CPU, each over the
    /// first's stdlib with a toolchain of its own, each taking the next test given until none is left, a project's main
    /// linked under <paramref name="binaries"/> when given. Answers each test's results, in the order given, as it
    /// completes.
    /// </summary>
    private static Queue Started(IReadOnlyList<Given> given, Worker first, string? binaries)
    {
        var queue = new Queue(given);
        var workers = Math.Min(Environment.ProcessorCount, given.Count);
        for (var index = 0; index < workers; index++)
        {
            var own = index == 0 ? first : null;
            var thread = new Thread(() => Work(own, first.Stdlib, queue, binaries), WorkerStack) { IsBackground = true };
            thread.Start();
        }

        return queue;
    }

    /// <summary>
    /// One worker: opens its toolchain unless it was given one, then runs the next test given that no worker took,
    /// until none is left, and closes its toolchain. A worker that cannot open takes no test: the first worker opened
    /// the same crt, so the others run every test. What a test throws ends that test alone.
    /// </summary>
    private static void Work(Worker? own, CompiledStdlib stdlib, Queue queue, string? binaries)
    {
        var worker = own ?? Reopened(stdlib);
        if (worker is null)
        {
            return;
        }

        using var toolchain = worker.Toolchain;
        while (queue.Take() is { } index)
        {
            var result = queue.Results[index];
            try
            {
                result.SetResult(queue.Given[index].Results(worker, binaries));
            }
            catch (Exception thrown)
            {
                result.SetException(thrown);
            }
        }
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

    /// <summary>Prints the test <paramref name="tested"/>: `ok`, or `FAIL` with each of its failures; answers whether it passed.</summary>
    private static bool Report(TestResult tested)
    {
        if (tested.Failures.Count == 0)
        {
            Console.WriteLine(Pass + tested.Name);
            return true;
        }

        foreach (var failure in tested.Failures)
        {
            var lines = failure.Split('\n');
            Console.Error.WriteLine($"{Fail}{tested.Name}: {lines[0]}");
            foreach (var line in lines.Skip(1))
            {
                Console.Error.WriteLine(Detail + line);
            }
        }

        return false;
    }
}
