using CkLang.Compiler.Driver;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.CLI;

/// <summary>
/// One compiler test held to its trap and expected lines, as tests/cktest/README.md defines them. Each verb a line names
/// runs at most once, and a line reads the verb's output the way it reads `ckc`'s: what the verb prints and what it
/// reports, together. A defect the verb hits is output too, so one test cannot stop the others.
/// </summary>
public sealed class TestRun(CkTest test, Stdlib stdlib, Toolchain toolchain)
{
    private const string CheckClean = "check clean";
    private const string Clean = "clean";
    private const string IsClean = "is clean";
    private const string Comment = "//";
    private const string RunsPrefix = "runs: ";
    private const string TypecheckPrefix = "typecheck: ";
    private const string BuildFailed = "ckc run: build failed";
    private const string Defect = "Unhandled exception. ";
    private const string PageExtension = ".ck";
    private const string CodeEnd = ":";
    private const string AtStart = ": ";
    private const string ColumnStart = ", ";
    private const string ReportSeparator = ", ";
    private const string VerbEnd = " ";
    private const string HirSpansVerb = Verbs.HirVerb + " --spans";
    private const string HirSymbolsVerb = Verbs.HirVerb + " --symbols";
    private const int TrapLines = 6;
    private const int VerbLines = 6;
    private const int RunLines = 7;

    /// <summary>
    /// The verbs an expected line may name, each printing what it prints for `ckc`, and whether a line holds when it is
    /// a whole line of that output, as a `hir` line pins a whole item, or when the output contains it anywhere.
    /// </summary>
    private static readonly IReadOnlyDictionary<string, (Func<TestRun, TextWriter, int> Print, bool Whole)> Printers =
        new Dictionary<string, (Func<TestRun, TextWriter, int>, bool)>(StringComparer.Ordinal)
        {
            [Verbs.CheckVerb] = ((run, output) => Verbs.Check(run.Load, output), false),
            [Verbs.MemoryVerb] = ((run, output) => Verbs.Memory(run.Load, [], output), false),
            [Verbs.FlowVerb] = ((run, output) => Verbs.Flow(run.Load, output), false),
            [Verbs.HirVerb] = ((run, output) => Verbs.Hir(run.Parsed, spans: false, output), true),
            [HirSpansVerb] = ((run, output) => Verbs.Hir(run.Parsed, spans: true, output), true),
            [HirSymbolsVerb] = ((run, output) => Verbs.Symbols(run.Parsed, output), true),
        };

    private readonly Lazy<Stdlib> _stdlib = new(() => test.Over(stdlib));
    private Lazy<Project>? _parsed;
    private Lazy<CheckedProject>? _checked;
    private readonly Dictionary<string, string> _outputs = new(StringComparer.Ordinal);
    private (string Output, string Report)? _run;

    /// <summary>What failed, one entry per line that does not hold: its message, then the output that tells why.</summary>
    public IReadOnlyList<string> Failed()
    {
        var failures = new List<string>();
        if (test.Expected.Contains(CheckClean))
        {
            failures.AddRange(RoundTrips());
        }

        failures.AddRange(Invariants());
        failures.AddRange(test.Traps.Where(line => line.Length > 0).Select(Trap).OfType<string>());
        failures.AddRange(test.Expected.Where(line => line.Length > 0 && !line.StartsWith(Comment, StringComparison.Ordinal))
            .Select(Expectation).OfType<string>());
        return failures;
    }

    /// <summary>
    /// What every test holds whatever its lines say, once its project parses: every node of its HIR, the stdlib's units
    /// included, lies in the node that holds it, as <see cref="SpanRule"/> says, every slot of a node is one it lists,
    /// as <see cref="SlotRule"/> says, every name points at the one symbol its declaration holds, as
    /// <see cref="IdentityRule"/> says, every local and lambda is owned by the very symbol its enclosing declaration holds,
    /// as <see cref="OwnerRule"/> says, and the resolver and the checker agree on every name, as <see cref="Agreement"/> says.
    /// </summary>
    private IEnumerable<string> Invariants()
    {
        Project? project = null;
        if (Capture(new StringWriter(), () =>
            {
                project = Parsed();
                return 0;
            }) != 0)
        {
            return [];
        }

        var broken = SpanRule.Violations(project!.Hir).ToList();
        var escaped = SlotRule.Violations(project.Hir).ToList();
        var split = IdentityRule.Violations(project.Hir).ToList();
        var misowned = OwnerRule.Violations(project.Hir).ToList();
        var disagreements = new List<string>();
        Capture(new StringWriter(), () =>
        {
            disagreements.AddRange(Agreement.Of(project, _stdlib.Value));
            return 0;
        });
        return [
            .. broken.Count == 0 ? [] : new[] { string.Join('\n', ["the HIR breaks its span rule:", .. broken.Take(VerbLines)]) },
            .. escaped.Count == 0 ? [] : new[] { string.Join('\n', ["the HIR breaks its slot rule:", .. escaped.Take(VerbLines)]) },
            .. split.Count == 0 ? [] : new[] { string.Join('\n', ["the HIR breaks its identity rule:", .. split.Take(VerbLines)]) },
            .. misowned.Count == 0 ? [] : new[] { string.Join('\n', ["the HIR breaks its owner rule:", .. misowned.Take(VerbLines)]) },
            .. disagreements.Count == 0 ? [] : new[] { string.Join('\n', ["the resolver and the checker disagree:", .. disagreements.Take(VerbLines)]) }];
    }

    /// <summary>Only a program that checks clean has a whole tree to print back, so only its `.ck` pages round-trip.</summary>
    private IEnumerable<string> RoundTrips()
    {
        foreach (var page in test.Pages.Keys.Where(page => page.EndsWith(PageExtension, StringComparison.Ordinal)).Order(StringComparer.Ordinal))
        {
            var output = new StringWriter();
            var status = Capture(output, () =>
            {
                var failure = Verbs.RoundTripFailure(_stdlib.Value, test.Page(page));
                output.WriteLine(failure);
                return failure is null ? 0 : 1;
            });
            if (status != 0)
            {
                yield return With($"{page} does not round-trip:", output.ToString(), VerbLines);
            }
        }
    }

    /// <summary>A trap line `code: line, column` holds when `check` reports `:line:column: error[code]`.</summary>
    private string? Trap(string line)
    {
        var code = Before(line, CodeEnd);
        var at = After(line, AtStart);
        var want = $":{Before(at, ColumnStart)}:{After(at, ColumnStart)}: error[{code}]";
        var output = Output(Verbs.CheckVerb);
        return output.Contains(want, StringComparison.Ordinal) ? null : With($"`check` does not trap `{line}`:", output, TrapLines);
    }

    private string? Expectation(string line)
    {
        if (line.StartsWith(RunsPrefix, StringComparison.Ordinal) || line.StartsWith(TypecheckPrefix, StringComparison.Ordinal))
        {
            return Answers(line) ? null : With($"`run` does not answer `{line}`:", Ran().Output, RunLines);
        }

        var verb = Printers.Keys.Where(key => line.StartsWith(key + VerbEnd, StringComparison.Ordinal)).MaxBy(key => key.Length);
        if (verb is null)
        {
            return $"`{line}` is not an expectation the gate knows";
        }

        var want = line[(verb.Length + VerbEnd.Length)..];
        want = want == Clean ? IsClean : want;
        var output = Output(verb);
        return Printers[verb].Whole
            ? output.ReplaceLineEndings("\n").Split('\n').Contains(want, StringComparer.Ordinal) ? null : With($"`{verb}` output has no line `{want}`:", output, VerbLines)
            : output.Contains(want, StringComparison.Ordinal) ? null : With($"`{verb}` output does not contain `{want}`:", output, VerbLines);
    }

    /// <summary>`runs: n` holds when the run reports `exit n`; `typecheck: code` when the build fails naming the code.</summary>
    private bool Answers(string line)
    {
        var (output, report) = Ran();
        if (line.StartsWith(RunsPrefix, StringComparison.Ordinal))
        {
            var want = $"exit {line[RunsPrefix.Length..]}";
            return report.EndsWith(ReportSeparator + want, StringComparison.Ordinal)
                || report.Contains(ReportSeparator + want + ReportSeparator, StringComparison.Ordinal);
        }

        return report.StartsWith(BuildFailed, StringComparison.Ordinal) && output.Contains(line[TypecheckPrefix.Length..], StringComparison.Ordinal);
    }

    private (string Output, string Report) Ran()
    {
        if (_run is { } run)
        {
            return run;
        }

        var output = new StringWriter();
        var report = string.Empty;
        Capture(output, () =>
        {
            int status;
            (status, report) = Verbs.Run(verbose: false, output, Load, toolchain, silent: true);
            return status;
        });
        output.WriteLine(report);
        _run = (output.ToString(), report);
        return _run.Value;
    }

    /// <summary>What `check`, `memory`, `flow`, `hir` or `hir --spans` prints for the test, run once.</summary>
    private string Output(string verb)
    {
        if (_outputs.TryGetValue(verb, out var cached))
        {
            return cached;
        }

        var output = new StringWriter();
        Capture(output, () => Printers[verb].Print(this, output));
        return _outputs[verb] = output.ToString();
    }

    /// <summary>The test's project, parsed with its HIR once for every verb; a refusal is cached and reported by each verb alike.</summary>
    private Project Parsed() => (_parsed ??= new(() => Project.Load(test.Project, _stdlib.Value))).Value;

    /// <summary>The test's project, checked once for every verb; a refusal is cached and reported by each verb alike.</summary>
    private CheckedProject Load() => (_checked ??= new(() => CheckedProject.Load(Parsed(), _stdlib.Value))).Value;

    /// <summary>Runs a verb into <paramref name="output"/>: a reported failure prints there, and so does a defect.</summary>
    private static int Capture(StringWriter output, Func<int> verb)
    {
        try
        {
            return Failures.Guard(verbose: false, output, verb);
        }
        catch (Exception defect)
        {
            output.WriteLine(Defect + defect);
            return 1;
        }
    }

    private static string With(string message, string output, int lines) =>
        string.Join('\n', [message, .. output.Split('\n').Take(lines)]).TrimEnd('\n');

    /// <summary>The text before the first <paramref name="separator"/>, or all of it, as the shell's `${x%%sep*}`.</summary>
    private static string Before(string text, string separator)
    {
        var index = text.IndexOf(separator, StringComparison.Ordinal);
        return index < 0 ? text : text[..index];
    }

    /// <summary>The text after the first <paramref name="separator"/>, or all of it, as the shell's `${x#*sep}`.</summary>
    private static string After(string text, string separator)
    {
        var index = text.IndexOf(separator, StringComparison.Ordinal);
        return index < 0 ? text : text[(index + separator.Length)..];
    }
}
