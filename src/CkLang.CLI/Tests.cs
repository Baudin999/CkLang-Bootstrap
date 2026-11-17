using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// `ckc test`: holds every compiler test given, or under each directory given, to its expectations in one process.
/// The stdlib is read and parsed once and the crt assembled once; only a line that runs the program or a `binary` line writes a binary, to the
/// toolchain's scratch directory. Prints `ok` or `FAIL` per test, then a summary, and exits 1 when any test fails.
/// </summary>
public static class Tests
{
    private const string Pass = "ok    ";
    private const string Fail = "FAIL  ";
    private const string Detail = "      ";

    public static int Run(Options options)
    {
        var tests = new List<(string File, string Name)>();
        foreach (var path in options.Paths)
        {
            if (Directory.Exists(path))
            {
                tests.AddRange(CkTest.Under(path));
            }
            else if (CkTest.Is(path))
            {
                tests.Add((path, CkTest.NameOf(path)));
            }
            else
            {
                return Verbs.Refuse($"{path} is neither a directory nor a .cktest file");
            }
        }

        var sink = new ErrorSink(new SourceMap());
        return Failures.Guard(options.Verbose, Console.Error, sink, () =>
        {
            if (tests.Count == 0)
            {
                sink.Report($"no .cktest file under {string.Join(", ", options.Paths)}");
                return null;
            }

            if (Stdlib.Load(options.Stdlib, sink, PhaseClock.Unmeasured) is not { } stdlib)
            {
                return null;
            }

            if (Toolchain.Open(Verbs.CrtSource, sink, PhaseClock.Unmeasured) is not { } opened)
            {
                return null;
            }

            using var toolchain = opened;
            var failed = 0;
            foreach (var (file, name) in tests)
            {
                var failures = new TestRun(CkTest.Read(file, name), stdlib, toolchain).Failed();
                if (failures.Count == 0)
                {
                    Console.WriteLine(Pass + name);
                    continue;
                }

                failed++;
                foreach (var failure in failures)
                {
                    var lines = failure.Split('\n');
                    Console.Error.WriteLine($"{Fail}{name}: {lines[0]}");
                    foreach (var line in lines.Skip(1))
                    {
                        Console.Error.WriteLine(Detail + line);
                    }
                }
            }

            Console.WriteLine($"ckc test: {tests.Count - failed} of {tests.Count} passed");
            return failed == 0 ? 0 : 1;
        });
    }
}
