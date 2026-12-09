using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// `ckc test`: runs every test given, in one process. A project directory's tests are its `test fn`s, each the root of
/// a run of its own, as <see cref="ProjectTests"/> runs them. A `.cktest` file is a compiler test held to its
/// expectations, the run of its one `test fn` among them, and a directory that is no project holds compiler tests.
/// The tests run on one worker per CPU the process may use. Each worker reads and parses the stdlib once and assembles
/// the crt once, and writes a binary only to its own toolchain's scratch directory, so no two workers share a source
/// map or a file. Prints `ok` or `FAIL` per test in the order given, then `tests: N passed, M failed`, and exits 1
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
    private sealed record Given(string? Project, string? File, string? Name);

    /// <summary>What one worker compiles against: its own stdlib, read into its own map, and its own toolchain.</summary>
    private sealed record Worker(Stdlib Stdlib, Toolchain Toolchain);

    /// <summary>The tests given, which the workers take one at a time, and each one's results, in the order given.</summary>
    private sealed class Queue(IReadOnlyList<Given> given)
    {
        private int _taken = -1;

        public IReadOnlyList<Given> Given => given;

        public IReadOnlyList<TaskCompletionSource<IReadOnlyList<(string Name, IReadOnlyList<string> Failures)>>> Results { get; } =
            [.. given.Select(_ => new TaskCompletionSource<IReadOnlyList<(string Name, IReadOnlyList<string> Failures)>>())];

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
                given.Add(new Given(path, null, null));
            }
            else if (Directory.Exists(path))
            {
                given.AddRange(CkTest.Under(path).Select(test => new Given(null, test.File, test.Name)));
            }
            else if (CkTest.Is(path))
            {
                given.Add(new Given(null, path, CkTest.NameOf(path)));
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

            var queue = Started(given, first, options);
            var passed = 0;
            var failed = 0;
            foreach (var result in queue.Results)
            {
                foreach (var (name, failures) in result.Task.GetAwaiter().GetResult())
                {
                    if (Report(name, failures))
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
    /// A worker over the stdlib in <paramref name="directory"/>, read into the map of <paramref name="sink"/>; null when
    /// the stdlib is refused or the crt does not assemble, and why is in the sink.
    /// </summary>
    private static Worker? Opened(string directory, ErrorSink sink)
    {
        if (Stdlib.Load(directory, sink, PhaseClock.Unmeasured) is not { } stdlib)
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
    /// Starts the workers: <paramref name="first"/>, opened by the caller, and one more per further CPU, each taking the
    /// next test given until none is left. Answers each test's results, in the order given, as it completes.
    /// </summary>
    private static Queue Started(IReadOnlyList<Given> given, Worker first, Options options)
    {
        var queue = new Queue(given);
        var workers = Math.Min(Environment.ProcessorCount, given.Count);
        for (var index = 0; index < workers; index++)
        {
            var own = index == 0 ? first : null;
            var thread = new Thread(() => Work(own, queue, options), WorkerStack) { IsBackground = true };
            thread.Start();
        }

        return queue;
    }

    /// <summary>
    /// One worker: opens its stdlib and toolchain unless it was given them, then runs the next test given that no
    /// worker took, until none is left, and closes its toolchain. What it throws ends the test it worked on.
    /// </summary>
    private static void Work(Worker? own, Queue queue, Options options)
    {
        var sink = new ErrorSink(new SourceMap());
        var worker = own ?? Opened(options.Stdlib, sink);
        try
        {
            while (queue.Take() is { } index)
            {
                var result = queue.Results[index];
                if (worker is null)
                {
                    result.SetException(new InvalidOperationException($"a worker could not open the stdlib and the crt the first worker opened: {Printed(sink)}"));
                    continue;
                }

                try
                {
                    result.SetResult(Results(queue.Given[index], worker, options.Output));
                }
                catch (Exception thrown)
                {
                    result.SetException(thrown);
                }
            }
        }
        finally
        {
            worker?.Toolchain.Dispose();
        }
    }

    /// <summary>The test <paramref name="given"/>'s results, by name, with why each failed, empty when it passed.</summary>
    private static IReadOnlyList<(string Name, IReadOnlyList<string> Failures)> Results(Given given, Worker worker, string? binaries)
    {
        if (given.Project is { } project)
        {
            return [.. new ProjectTests(project, worker.Stdlib, worker.Toolchain, binaries).Run().Select(result => (result.Name, result.Failures))];
        }

        return [(given.Name!, new TestRun(CkTest.Read(given.File!, given.Name!), worker.Stdlib, worker.Toolchain).Failed())];
    }

    private static string Printed(ErrorSink sink)
    {
        var output = new StringWriter();
        Failures.Print(false, output, sink, _ => true);
        return output.ToString().TrimEnd('\n');
    }

    /// <summary>Prints the test <paramref name="name"/>: `ok`, or `FAIL` with each of its <paramref name="failures"/>; answers whether it passed.</summary>
    private static bool Report(string name, IReadOnlyList<string> failures)
    {
        if (failures.Count == 0)
        {
            Console.WriteLine(Pass + name);
            return true;
        }

        foreach (var failure in failures)
        {
            var lines = failure.Split('\n');
            Console.Error.WriteLine($"{Fail}{name}: {lines[0]}");
            foreach (var line in lines.Skip(1))
            {
                Console.Error.WriteLine(Detail + line);
            }
        }

        return false;
    }
}
