using System.Globalization;
using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser;

namespace CkLang.CLI;

/// <summary>
/// One compiler test held to its refusals, warnings and expected lines, as tests/cktest/README.md defines them.
/// Each verb a line names runs at most once, and a line reads the verb's output the way it reads `ckc`'s: what the verb
/// prints and what it reports, together. A defect the verb hits is output too, so one test cannot stop the others, and
/// a defect of the compiler in the sink fails the test whatever its lines say. Every verb of one test reports into the
/// test's one sink, as one compile does, and each phase it runs is a phase of <paramref name="clock"/>.
/// </summary>
public sealed class TestRun(CkTest test, CompiledStdlib stdlib, Toolchain toolchain, PhaseClock clock)
{
    private const string CheckClean = "check clean";
    private const string Clean = "clean";
    private const string IsClean = "is clean";
    private const string Comment = "//";
    private const string TypecheckPrefix = "typecheck: ";
    private const string StderrPrefix = "stderr ";
    private const string TouchesPrefix = "touches: ";
    private const string AbsentPrefix = "no ";
    private const string Bytes = " B";
    private const string Untouched = "none";
    private const string BuildFailed = "ckc run: build failed";

    private const string InvariantEnd = ":";
    private const string AtStart = ": ";
    private const string ColumnStart = ", ";
    private const string ErrorMark = ": error";
    private const string WarningMark = ": warning";
    private const string RefusalSeparator = "; ";
    private const string CodeClose = "]";
    private const char PlaceSeparator = ':';
    private const string VerbEnd = " ";
    private const char PathStart = '/';

    /// <summary>How long a served program waits with no request, after the last, while the test reads its processor time.</summary>
    private static readonly TimeSpan IdleWindow = TimeSpan.FromMilliseconds(300);

    /// <summary>The processor time a waiting program may spend across <see cref="IdleWindow"/>: a loop that sleeps in the kernel spends next to none.</summary>
    private static readonly TimeSpan IdleBudget = TimeSpan.FromMilliseconds(30);
    private const string CheckVerboseVerb = Verbs.CheckVerb + " --verbose";
    private const string FlowVerboseVerb = Verbs.FlowVerb + " --verbose";
    private const string MainName = "main";
    private const string AssemblyMainVerb = Verbs.AssemblyVerb + " " + MainName;
    private const string HirSpansVerb = Verbs.HirVerb + " --spans";
    private const string HirSymbolsVerb = Verbs.HirVerb + " --symbols";
    private const string MemoryAtVerb = Verbs.MemoryVerb + " at ";
    private const string AssemblyAtVerb = Verbs.AssemblyVerb + " at ";

    /// <summary>The verbs a line names with a place after them, as `memory at Main.ck:3:8`.</summary>
    private static readonly string[] PlacedVerbs = [MemoryAtVerb, AssemblyAtVerb];
    private const int VerbLines = 6;
    private const int RunLines = 7;
    private const int DefectLines = 16;

    /// <summary>
    /// The verbs an expected line may name, each printing what it prints for `ckc`; whether a line holds when it is a
    /// whole line of that output, as a `hir` line pins a whole item, or when the output contains it anywhere; and whether
    /// a refusal prints verbose, with its source line and help, as `ckc --verbose` prints it.
    /// </summary>
    private static readonly IReadOnlyDictionary<string, (Func<TestRun, TextWriter, int?> Print, bool Whole, bool Verbose)> Printers =
        new Dictionary<string, (Func<TestRun, TextWriter, int?>, bool, bool)>(StringComparer.Ordinal)
        {
            [Verbs.CheckVerb] = ((run, output) => Verbs.Check(run.Load, output), false, false),
            [CheckVerboseVerb] = ((run, output) => Verbs.Check(run.Load, output), false, true),
            [FlowVerboseVerb] = ((run, output) => Verbs.Flow(run.Load, output), false, true),
            [Verbs.MemoryVerb] = ((run, output) => Verbs.Memory(run.Load, [], MemoryLines.Lines, output), false, false),
            [Verbs.AssemblyVerb] = ((run, output) => Verbs.Assembly(run.Load, null, output), false, false),
            [AssemblyMainVerb] = ((run, output) => Verbs.Assembly(run.Load, MainName, output), false, false),
            [Verbs.FlowVerb] = ((run, output) => Verbs.Flow(run.Load, output), true, false),
            [Verbs.BinaryVerb] = ((run, output) => Verbs.Binary(run.Load, run.Toolchain, output), false, false),
            [Verbs.HirVerb] = ((run, output) => Verbs.Hir(run.Parsed, spans: false, output), true, false),
            [HirSpansVerb] = ((run, output) => Verbs.Hir(run.Parsed, spans: true, output), true, false),
            [HirSymbolsVerb] = ((run, output) => Verbs.Symbols(run.Parsed, output), true, false),
        };

    private readonly ErrorSink _sink = stdlib.CompileSink();
    private Lazy<Stdlib?>? _stdlib;
    private Lazy<CompiledStdlib?>? _compiled;
    private Lazy<Project?>? _parsed;
    private Lazy<Rooted?>? _checked;
    private readonly Dictionary<string, string> _outputs = new(StringComparer.Ordinal);
    private (string Output, string Report, StackInspector.Inspection? Inspection)? _run;

    /// <summary>What failed, one entry per line that does not hold: its message, then the output that tells why.</summary>
    public IReadOnlyList<string> Failed()
    {
        var failures = new List<string>();
        if (test.Expected.Contains(CheckClean))
        {
            failures.AddRange(RoundTrips());
        }

        failures.AddRange(Broken());
        if (Refused() is { } unrefused)
        {
            failures.Add(unrefused);
        }

        failures.AddRange(test.Expected.Where(line => line.Length > 0 && !line.StartsWith(Comment, StringComparison.Ordinal))
            .Select(Expectation).OfType<string>());
        if (Warned() is { } unwarned)
        {
            failures.Add(unwarned);
        }

        failures.AddRange(Served());
        if (Overran() is { } overran)
        {
            failures.Add(overran);
        }

        if (Unended() is { } unended)
        {
            failures.Add(unended);
        }

        if (_sink.Defective)
        {
            failures.Add(With("the compiler hits a defect:", string.Join('\n', _sink.Diagnostics.Where(diagnostic => diagnostic.Kind == DiagnosticKind.Compiler)
                .Select(diagnostic => DiagnosticRenderer.Render(diagnostic, _sink, verbose: true))), DefectLines));
        }

        return failures;
    }

    /// <summary>
    /// What every test holds whatever its lines say, once its project parses: the one set <see cref="Invariants"/>
    /// holds, each on its own, so one invariant's throw hides no other's violations. What they threw is a defect of the
    /// compiler, reported into the test's sink, which fails the test.
    /// </summary>
    private IEnumerable<string> Broken()
    {
        Project? project = null;
        if (Capture(new StringWriter(), () =>
            {
                project = Parsed();
                return project is null ? null : 0;
            }) != 0)
        {
            return [];
        }

        var broken = new List<string>();
        foreach (var rule in Invariants.Broken(project!))
        {
            broken.Add(string.Join('\n', [rule.Invariant + InvariantEnd, .. rule.Violations.Take(VerbLines)]));
        }

        return broken;
    }

    /// <summary>Only a program that checks clean has a whole tree to print back, so only its `.ck` and `.ckh` pages round-trip.</summary>
    private IEnumerable<string> RoundTrips()
    {
        if (Over() is not { } stdlib)
        {
            yield break;
        }

        foreach (var page in test.Pages.Keys.Where(Project.IsParsed).Order(StringComparer.Ordinal))
        {
            var output = new StringWriter();
            var sink = new ErrorSink(_sink.Map);
            var status = Capture(output, () => Verbs.Parsed(stdlib, test.Page(page, sink.Map), sink) is { } tree ? Verbs.Verified(tree, sink) : null,
                sink: sink);
            if (status != 0)
            {
                yield return With($"{page} does not round-trip:", output.ToString(), VerbLines);
            }
        }
    }

    /// <summary>
    /// The `# refusals` lines hold when `check` reports exactly those refusals, each as `code: line, column`, `error` for
    /// one without a code, in the order it reports them, and no other. A test with no `# refusals` line holds when its
    /// program checks with no refusal.
    /// </summary>
    private string? Refused() => Exactly(Verbs.CheckVerb, ErrorMark, test.Refusals);

    /// <summary>
    /// The `# warnings` lines hold when `check`, which proves the program, reports exactly those warnings, each as
    /// `code: line, column`, in the order it reports them, and no other. A test with no `# warnings` line holds when
    /// its program gets no warning.
    /// </summary>
    private string? Warned() => Exactly(Verbs.CheckVerb, WarningMark, test.Warnings);

    /// <summary>
    /// Null when <paramref name="verb"/> prints exactly the diagnostics <paramref name="lines"/> name, each of the kind
    /// <paramref name="mark"/> reads, in order, and no other of that kind; else what it prints instead.
    /// </summary>
    private string? Exactly(string verb, string mark, IReadOnlyList<string> lines)
    {
        IReadOnlyList<string> want = [.. lines.Where(line => line.Length > 0)];
        var output = Output(verb);
        IReadOnlyList<string> reported = [.. output.ReplaceLineEndings("\n").Split('\n').Select(line => Reported(line, mark)).OfType<string>()];
        return reported.SequenceEqual(want, StringComparer.Ordinal) ? null : With(
            $"`{verb}` reports `{string.Join(RefusalSeparator, reported)}`, not exactly `{string.Join(RefusalSeparator, want)}`:", output, VerbLines);
    }

    /// <summary>
    /// A diagnostic a verb prints, `path:line:column: error[code]: …` when <paramref name="mark"/> is `: error`, as
    /// `code: line, column`, `error` for a refusal without a code; null for any other line.
    /// </summary>
    private static string? Reported(string line, string mark)
    {
        var error = line.IndexOf(mark, StringComparison.Ordinal);
        var place = error < 0 ? [] : line[..error].Split(PlaceSeparator);
        if (place.Length < 3)
        {
            return null;
        }

        var head = line[(error + mark.Length)..];
        var code = Before(head[1..], CodeClose);
        return $"{code}{AtStart}{place[^2]}{ColumnStart}{place[^1]}";
    }

    private string? Expectation(string line)
    {
        if (line.StartsWith(TypecheckPrefix, StringComparison.Ordinal))
        {
            var ran = Ran();
            return ran.Report.StartsWith(BuildFailed, StringComparison.Ordinal) && ran.Output.Contains(line[TypecheckPrefix.Length..], StringComparison.Ordinal)
                ? null : With($"`run` does not answer `{line}`:", ran.Output, RunLines);
        }

        if (EndLine.Is(line))
        {
            if (EndLine.Parse(line, out var malformed) is not { } end)
            {
                return $"`{line}` is not a line that says how the program ends: {malformed}";
            }

            var ran = Ran();
            var tested = Load()?.Root.Test ?? false;
            return end.Failed(ran.Inspection, tested) is { } failed ? With(failed, ran.Inspection?.Errors + ran.Output, RunLines) : null;
        }

        if (line.StartsWith(StderrPrefix, StringComparison.Ordinal))
        {
            var ran = Ran();
            var errors = ran.Inspection?.Errors ?? string.Empty;
            var written = line[StderrPrefix.Length..];
            return errors.Contains(written, StringComparison.Ordinal) ? null
                : With($"the program under `run` writes no `{written}` on stderr:", errors + ran.Output, RunLines);
        }

        if (line.StartsWith(FrameLine.Prefix, StringComparison.Ordinal))
        {
            if (FrameLine.Parse(line, out var malformed) is not { } frame)
            {
                return $"`{line}` is not a frame line: {malformed}";
            }

            var failed = frame.Failed(Ran().Inspection, _sink);
            return failed is null ? null : With(failed, Ran().Output, RunLines);
        }

        if (line.StartsWith(StateLine.Prefix, StringComparison.Ordinal))
        {
            if (StateLine.Parse(line, out var malformed) is not { } state)
            {
                return $"`{line}` is not a state line: {malformed}";
            }

            var failed = state.Failed(Ran().Inspection);
            return failed is null ? null : With(failed, Ran().Output, RunLines);
        }

        if (line.StartsWith(TouchesPrefix, StringComparison.Ordinal))
        {
            var ran = Ran();
            var touched = ran.Inspection switch
            {
                null => null,
                { Deepest: { } deepest } => string.Create(CultureInfo.InvariantCulture, $"{deepest}{Bytes}"),
                _ => Untouched,
            };
            return touched == line[TouchesPrefix.Length..] ? null
                : With(touched is null ? $"no inspected run answers `{line}`:"
                    : $"the run touches {touched} of its stack, not `{line}`:", ran.Output, RunLines);
        }

        if (line.StartsWith(ReasonLines.Prefix, StringComparison.Ordinal))
        {
            return Reasoned(line[ReasonLines.Prefix.Length..]);
        }

        if (line.StartsWith(AbsentPrefix, StringComparison.Ordinal))
        {
            return Printed(line[AbsentPrefix.Length..], absent: true);
        }

        return Printed(line, absent: false);
    }

    /// <summary>Whether a diagnostic `check` reports rests on the reason <paramref name="want"/> pins, as <see cref="ReasonLines"/> words it.</summary>
    private string? Reasoned(string want)
    {
        Output(Verbs.CheckVerb);
        var reasons = ReasonLines.Of(_sink);
        if (reasons.Contains(want, StringComparer.Ordinal))
        {
            return null;
        }

        return With($"no diagnostic of `check` rests on `{want}`; they rest on:", string.Join('\n', reasons), DefectLines);
    }

    /// <summary>
    /// Whether <paramref name="line"/>, a verb and what it prints, holds: the verb's output prints it, as a whole line
    /// or anywhere as the verb's printer says, or, when <paramref name="absent"/>, does not print it.
    /// </summary>
    private string? Printed(string line, bool absent)
    {
        if (VerbOf(line) is not { } verb)
        {
            return $"`{line}` is not an expectation the gate knows";
        }

        var printer = Printer(verb);

        var want = line[(verb.Length + VerbEnd.Length)..];
        want = want == Clean ? IsClean : want;
        var output = Output(verb);
        var prints = output.Contains(want, StringComparison.Ordinal);
        if (printer.Whole)
        {
            prints = output.ReplaceLineEndings("\n").Split('\n').Contains(want, StringComparer.Ordinal);
        }

        if (absent && prints)
        {
            return With($"`{verb}` output prints `{want}`, which the test says it does not:", output, VerbLines);
        }

        if (!absent && !prints && printer.Whole)
        {
            return With($"`{verb}` output has no line `{want}`:", output, VerbLines);
        }

        if (!absent && !prints)
        {
            return With($"`{verb}` output does not contain `{want}`:", output, VerbLines);
        }

        return null;
    }

    /// <summary>
    /// The verb <paramref name="line"/> names: `memory at` or `assembly at` and the place it writes, as
    /// `memory at Main.ck:3:8`, which prints the layout of the declaration there or the code of the function there, or
    /// else the longest verb of <see cref="Printers"/> it starts with; null when it names none.
    /// </summary>
    private static string? VerbOf(string line)
    {
        foreach (var placed in PlacedVerbs)
        {
            if (!line.StartsWith(placed, StringComparison.Ordinal))
            {
                continue;
            }

            var end = line.IndexOf(VerbEnd, placed.Length, StringComparison.Ordinal);
            if (end < 0)
            {
                return null;
            }

            return line[..end];
        }

        return Printers.Keys.Where(key => line.StartsWith(key + VerbEnd, StringComparison.Ordinal)).MaxBy(key => key.Length);
    }

    /// <summary>
    /// How <paramref name="verb"/>, as <see cref="VerbOf"/> names it, prints: as <see cref="Printers"/> says, or
    /// `memory` or `assembly` of its place.
    /// </summary>
    private static (Func<TestRun, TextWriter, int?> Print, bool Whole, bool Verbose) Printer(string verb)
    {
        if (Printers.TryGetValue(verb, out var printer))
        {
            return printer;
        }

        if (verb.StartsWith(AssemblyAtVerb, StringComparison.Ordinal))
        {
            var function = verb[AssemblyAtVerb.Length..];
            return ((run, output) => Verbs.Assembly(run.Load, function, output), false, false);
        }

        var place = verb[MemoryAtVerb.Length..];
        return ((run, output) => Verbs.Memory(run.Load, [place], MemoryLines.Lines, output), false, false);
    }

    /// <summary>
    /// The `# http` lines hold when the program, built and served by <see cref="WebHost"/> on the port its config writes,
    /// answers each request with its status and body, waits for the next asleep, spending next to no processor time
    /// while none comes, and ends with status 0 once its transport closes after the last.
    /// Each request is sent as an HTTP client sends it, and its lines come in pairs: the request, `GET /hello`, then
    /// its answer, `200 Hello, world`.
    /// </summary>
    private IReadOnlyList<string> Served()
    {
        IReadOnlyList<string> lines = [.. test.Http.Where(line => line.Length > 0 && !line.StartsWith(Comment, StringComparison.Ordinal))];
        if (lines.Count == 0)
        {
            return [];
        }

        if (lines.Count % 2 != 0)
        {
            return [$"the `# http` lines come in pairs, a request and its answer, and `{lines[^1]}` has no answer"];
        }

        var output = new StringWriter();
        var failures = new List<string>();
        Capture(output, () =>
        {
            if (Verbs.Port(Load(), _sink) is not { } port)
            {
                return null;
            }

            if (Verbs.Built(Load, toolchain) is not { } binary)
            {
                return null;
            }

            using var host = Verbs.Hosted(binary, port, _sink);
            if (host is null)
            {
                return null;
            }

            var serving = new Thread(host.Serve);
            serving.Start();
            using var client = new HttpClient { BaseAddress = new Uri(WebHost.Address(port)) };
            for (var index = 0; index < lines.Count; index += 2)
            {
                if (Answered(client, lines[index], lines[index + 1]) is { } failed)
                {
                    failures.Add(failed);
                }
            }

            var spent = host.Idle(IdleWindow);
            if (spent > IdleBudget)
            {
                failures.Add(string.Create(CultureInfo.InvariantCulture,
                    $"the program spends {spent.TotalMilliseconds:0} ms of the processor in the {IdleWindow.TotalMilliseconds:0} ms no request comes: its event loop spins while it waits"));
            }

            host.Stop();
            serving.Join();
            var status = host.Close();
            if (status != 0)
            {
                failures.Add($"the program ends with status {status} once its transport closes, not 0");
            }

            return 0;
        });
        if (failures.Count == 0 && output.ToString().Length > 0)
        {
            failures.Add(With("the program is not served:", output.ToString(), VerbLines));
        }

        return failures;
    }

    /// <summary>Null when the request <paramref name="request"/> gets the answer <paramref name="answer"/>, else what it gets.</summary>
    private static string? Answered(HttpClient client, string request, string answer)
    {
        var parts = request.Split(VerbEnd, 2);
        if (parts.Length != 2)
        {
            return $"`{request}` is not a request: write its method and its path, as `GET /hello`";
        }

        using var message = new HttpRequestMessage(new HttpMethod(parts[0]), parts[1].TrimStart(PathStart));
        using var response = client.Send(message);
        var body = response.Content.ReadAsStringAsync().GetAwaiter().GetResult();
        var got = string.Create(CultureInfo.InvariantCulture, $"{(int)response.StatusCode} {body}");
        if (got.TrimEnd() == answer.TrimEnd())
        {
            return null;
        }

        return $"`{request}` is answered `{got}`, not `{answer}`";
    }

    /// <summary>
    /// The promise of every program that runs, whatever its lines say: the deepest stack the run touched, as the
    /// inspector measures it on the running binary, lies within the stack the binary reserves. A run past it is the
    /// language's broken promise, a stack the compiler counted short.
    /// </summary>
    private string? Overran() =>
        _run?.Inspection is { Deepest: { } deepest, Reserved: var reserved } && deepest > reserved
            ? string.Create(CultureInfo.InvariantCulture,
                $"the run touches {deepest} B of its stack, past the {reserved} B the binary reserves: the stack the language promises is broken")
            : null;

    /// <summary>
    /// A test whose program runs says how it ends, whatever else its lines say: in one line, `returns:` with main's
    /// result or `crashes:` with its status, so no run goes unchecked and no two lines disagree.
    /// </summary>
    private string? Unended()
    {
        if (_run?.Inspection is null)
        {
            return null;
        }

        var ends = test.Expected.Count(EndLine.Is);
        return ends == 1 ? null
            : $"the program runs, and the test says how it ends in {ends} lines, not one `{EndLine.ReturnsPrefix.TrimEnd()}` or `{EndLine.CrashesPrefix.TrimEnd()}` line";
    }

    /// <summary>
    /// The run of the test's program, once: what `run` prints, its report, and what the inspector saw, null when the
    /// program was not built or not inspected. The run pauses where each of the test's `frame` and `state` lines reads.
    /// </summary>
    private (string Output, string Report, StackInspector.Inspection? Inspection) Ran()
    {
        if (_run is { } run)
        {
            return run;
        }

        var output = new StringWriter();
        var report = string.Empty;
        StackInspector.Inspection? inspection = null;
        Capture(output, () =>
        {
            int? status;
            (status, report, _) = Verbs.Run(Load, toolchain, binary =>
            {
                var rooted = Load()!;
                var label = rooted.Project.MainLabel(rooted.Root);
                inspection = clock.Measure(StackInspector.Phase, () => StackInspector.Inspect(binary, toolchain.Scratch, Pauses(), label, test.Input));
                return inspection.Status;
            }, clock);
            return status;
        });
        output.WriteLine(report);
        _run = (output.ToString(), report, inspection);
        return _run.Value;
    }

    /// <summary>The pause each `frame` and each `state` line of the test reads at, once each.</summary>
    private IReadOnlyList<StackInspector.Pause> Pauses()
    {
        var pauses = new List<StackInspector.Pause>();
        foreach (var line in test.Expected)
        {
            if (line.StartsWith(FrameLine.Prefix, StringComparison.Ordinal) && FrameLine.Parse(line, out _) is { } frame)
            {
                pauses.Add(frame.Pause);
            }

            if (line.StartsWith(StateLine.Prefix, StringComparison.Ordinal) && StateLine.Parse(line, out _) is { } state)
            {
                pauses.Add(state.Pause);
            }
        }

        return [.. pauses.Distinct()];
    }

    /// <summary>What a verb <see cref="VerbOf"/> names prints for the test, run once.</summary>
    private string Output(string verb)
    {
        if (_outputs.TryGetValue(verb, out var cached))
        {
            return cached;
        }

        var output = new StringWriter();
        var printer = Printer(verb);
        Capture(output, () => printer.Print(this, output), printer.Verbose);
        return _outputs[verb] = output.ToString();
    }

    /// <summary>The toolchain a verb that builds links the test's binary with, into its scratch directory.</summary>
    private Toolchain Toolchain => toolchain;

    /// <summary>The stdlib the test's pages parse against, read once; null when one of its pages is refused.</summary>
    private Stdlib? Over() => (_stdlib ??= new(() => test.Over(stdlib.Parsed, _sink))).Value;

    /// <summary>
    /// The stdlib the test compiles against, compiled once for every test, or for this test alone when its pages
    /// replace units; null when one of its pages is refused.
    /// </summary>
    private CompiledStdlib? Compiled() => (_compiled ??= new(() => Over() is { } over ? stdlib.For(over, _sink, clock) : null)).Value;

    /// <summary>The test's project, parsed with its HIR once for every verb; a refusal stays in the sink, which each verb reports alike.</summary>
    private Project? Parsed() =>
        (_parsed ??= new(() => Compiled() is { } compiled ? Project.Load(test.Project(_sink.Map), compiled, _sink, clock) : null)).Value;

    /// <summary>
    /// The test's project, checked once for every verb and started at its `test fn`, or at main when it holds none; a
    /// refusal stays in the sink, which each verb reports alike.
    /// </summary>
    private Rooted? Load() => (_checked ??= new(Started)).Value;

    private Rooted? Started()
    {
        if (Parsed() is not { } project)
        {
            return null;
        }

        if (CheckedProject.Load(project) is not { } loaded)
        {
            return null;
        }

        return test.Started(loaded, _sink);
    }

    /// <summary>
    /// Runs a verb into <paramref name="output"/>: what stops it prints there from <paramref name="sink"/>, the test's
    /// own when none is given, verbose when asked, a defect among it.
    /// </summary>
    private int Capture(StringWriter output, Func<int?> verb, bool verbose = false, ErrorSink? sink = null) =>
        Failures.Guard(verbose, output, sink ?? _sink, verb);

    private static string With(string message, string output, int lines) =>
        string.Join('\n', [message, .. output.Split('\n').Take(lines)]).TrimEnd('\n');

    /// <summary>The text before the first <paramref name="separator"/>, or all of it, as the shell's `${x%%sep*}`.</summary>
    private static string Before(string text, string separator)
    {
        var index = text.IndexOf(separator, StringComparison.Ordinal);
        return index < 0 ? text : text[..index];
    }
}
