using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// `ckc test`: runs every test given, in one process. A project directory's tests are its `test fn`s, each the root of
/// a run of its own, as <see cref="ProjectTests"/> runs them. A `.cktest` file is a compiler test held to its
/// expectations, the run of its one `test fn` among them, and a directory that is no project holds compiler tests. The
/// stdlib is read and parsed once and the crt assembled once; a binary is written only to the toolchain's scratch
/// directory. Prints `ok` or `FAIL` per test, then `tests: N passed, M failed`, and exits 1 when any test fails.
/// </summary>
public static class Tests
{
    private const string Pass = "ok    ";
    private const string Fail = "FAIL  ";
    private const string Detail = "      ";

    /// <summary>What a path given holds: a project's directory, or compiler tests by file and name.</summary>
    private sealed record Given(string? Project, IReadOnlyList<(string File, string Name)> CompilerTests);

    public static int Run(Options options)
    {
        var given = new List<Given>();
        foreach (var path in options.Paths)
        {
            if (Directory.Exists(path) && Project.IsProject(path))
            {
                given.Add(new Given(path, []));
            }
            else if (Directory.Exists(path))
            {
                given.Add(new Given(null, [.. CkTest.Under(path)]));
            }
            else if (CkTest.Is(path))
            {
                given.Add(new Given(null, [(path, CkTest.NameOf(path))]));
            }
            else
            {
                return Verbs.Refuse($"{path} is neither a directory nor a .cktest file");
            }
        }

        var sink = new ErrorSink(new SourceMap());
        return Failures.Guard(options.Verbose, Console.Error, sink, () =>
        {
            if (given.All(each => each.Project is null && each.CompilerTests.Count == 0))
            {
                sink.Report($"no project and no .cktest file under {string.Join(", ", options.Paths)}", ErrorCodes.TestsNotFound);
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
            var passed = 0;
            var failed = 0;
            foreach (var (name, failures) in given.SelectMany(each => Results(each, stdlib, toolchain)))
            {
                if (Report(name, failures))
                {
                    passed++;
                    continue;
                }

                failed++;
            }

            Console.WriteLine($"tests: {passed} passed, {failed} failed");
            return failed == 0 ? 0 : 1;
        });
    }

    /// <summary>Each test <paramref name="given"/> holds, by name, with why it failed, empty when it passed; run as it is reached.</summary>
    private static IEnumerable<(string Name, IReadOnlyList<string> Failures)> Results(Given given, Stdlib stdlib, Toolchain toolchain)
    {
        if (given.Project is { } project)
        {
            foreach (var result in new ProjectTests(project, stdlib, toolchain).Run())
            {
                yield return (result.Name, result.Failures);
            }

            yield break;
        }

        foreach (var (file, name) in given.CompilerTests)
        {
            yield return (name, new TestRun(CkTest.Read(file, name), stdlib, toolchain).Failed());
        }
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
