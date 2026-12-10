using System.Globalization;
using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Ir;

namespace CkLang.CLI;

/// <summary>
/// The tests of a project on disk: each `test fn` of its files is the root of a run of its own, with its own bounded
/// stack. The project compiles once, from every root, and each test links the binary that starts at it from that one
/// program and runs it under the inspector. A test passes when its run returns: a failed assert, an uncaught raise, a
/// stack the machine cannot give and a fatal signal each crash the run, which ends that test alone. Whatever else, the
/// run touches no more of its stack than the binary reserves. The project's HIR holds the one set of invariants every
/// compiler test holds. Given a directory for <paramref name="binaries"/>, the binary `main` starts at is linked from
/// the same program, under that directory at the project's full path, as `ckc build` links it. A relative
/// <paramref name="directory"/> is read from <paramref name="here"/>. The compile, each link and each inspected run is
/// a phase of <paramref name="clock"/>.
/// </summary>
public sealed class ProjectTests(string directory, Invocation here, CompiledStdlib stdlib, Toolchain toolchain, string? binaries, PhaseClock clock)
{
    private const string Separator = "::";

    /// <summary>
    /// Every test of the project, in source order, each named by the project's directory as given and the test's name,
    /// and the warnings of the project's compile. The project is checked, proven and lowered once, from every root, and
    /// each test's binary is linked from that one program; a project that does not check, or does not lower, is one
    /// failed result of its own name, and so is one whose HIR breaks an invariant or whose `main` does not link.
    /// </summary>
    public TestsRun Run()
    {
        var project = Path.TrimEndingDirectorySeparator(directory);
        var output = new StringWriter();
        var sink = new ErrorSink(stdlib.Sink.Map);
        stdlib.ReportTo(sink);
        IReadOnlyList<string> broken = [];
        CheckedProject? checkedProject = null;
        IrProgram? lir = null;
        var status = Failures.Guard(false, output, sink, () =>
        {
            if (Project.Load(directory, here.Here, stdlib, sink, clock) is not { } loaded)
            {
                return null;
            }

            broken = Broken(loaded);
            checkedProject = CheckedProject.Load(loaded);
            lir = checkedProject is null ? null : Compilation.Check(checkedProject);
            return lir is null ? null : 0;
        });
        if (status != 0 || checkedProject is null || lir is null)
        {
            var refused = $"the project does not check:\n{output}".TrimEnd('\n');
            return new TestsRun(string.Empty, [new TestResult(project, [refused, .. broken])]);
        }

        var results = new List<TestResult>();
        if (broken.Count > 0)
        {
            results.Add(new TestResult(project, broken));
        }

        if (binaries is not null && Unlinked(checkedProject, lir) is { } unlinked)
        {
            results.Add(new TestResult(project, [unlinked]));
        }

        foreach (var test in checkedProject.Tests)
        {
            results.Add(Ran(project, checkedProject, lir, test));
        }

        return new TestsRun(output.ToString(), results);
    }

    /// <summary>
    /// Each invariant the project's HIR breaks, as parsed and resolved, with every violation, as `ckc invariants` holds
    /// it; what one threw is a defect of the compiler, reported into the project's sink, which fails the project.
    /// </summary>
    private static IReadOnlyList<string> Broken(Project project)
    {
        var broken = new List<string>();
        foreach (var rule in Invariants.Broken(project))
        {
            broken.Add(string.Join('\n', [$"the HIR breaks an invariant: {rule.Invariant}", .. rule.Violations]));
        }

        return broken;
    }

    /// <summary>Links the binary `main` starts at under <see cref="binaries"/>; answers why it does not link, or null when it links.</summary>
    private string? Unlinked(CheckedProject checkedProject, IrProgram lir)
    {
        var output = new StringWriter();
        var binary = Path.Join(binaries, here.Read(directory));
        var status = Failures.Guard(false, output, checkedProject.Sink, () =>
        {
            Directory.CreateDirectory(Path.GetDirectoryName(binary)!);
            return Compilation.Link(checkedProject, lir, checkedProject.Main, toolchain, binary) ? 0 : null;
        });
        return status == 0 ? null : $"main does not link:\n{output}".TrimEnd('\n');
    }

    /// <summary>The run of <paramref name="test"/>, linked from <paramref name="lir"/>, the one program of <paramref name="checkedProject"/>, and inspected.</summary>
    private TestResult Ran(string project, CheckedProject checkedProject, IrProgram lir, HirFn test)
    {
        var output = new StringWriter();
        var name = project + Separator + test.Name.Text;
        StackInspector.Inspection? inspection = null;
        var status = Failures.Guard(false, output, checkedProject.Sink, () =>
        {
            var binary = Path.Combine(toolchain.Scratch, test.Name.Text);
            if (!Compilation.Link(checkedProject, lir, test, toolchain, binary))
            {
                return null;
            }

            inspection = clock.Measure(StackInspector.Phase, () => StackInspector.Inspect(binary, toolchain.Scratch, [], null, []));
            return 0;
        });
        if (status != 0 || inspection is null)
        {
            return new TestResult(name, [$"the test does not run:\n{output}".TrimEnd('\n')]);
        }

        return new TestResult(name, Failed(inspection));
    }

    /// <summary>Why the inspected run of a test fails: it did not return, or it touched past the stack its binary reserves.</summary>
    private static IReadOnlyList<string> Failed(StackInspector.Inspection inspection)
    {
        var failures = new List<string>();
        if (inspection.Status != 0)
        {
            failures.Add(string.Create(CultureInfo.InvariantCulture, $"the run crashes with exit {inspection.Status}:\n{inspection.Errors}").TrimEnd('\n'));
        }

        if (inspection.Deepest is { } deepest && deepest > inspection.Reserved)
        {
            failures.Add(string.Create(CultureInfo.InvariantCulture,
                $"the run touches {deepest} B of its stack, past the {inspection.Reserved} B the binary reserves: the stack the language promises is broken"));
        }

        return failures;
    }
}
