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
/// run touches no more of its stack than the binary reserves.
/// </summary>
public sealed class ProjectTests(string directory, Stdlib stdlib, Toolchain toolchain)
{
    private const string Separator = "::";

    /// <summary>One test: its name, the project's and the test's, and why it failed, empty when it passed.</summary>
    public sealed record Result(string Name, IReadOnlyList<string> Failures);

    /// <summary>
    /// Every test of the project, in source order. The project is checked, proven and lowered once, from every root,
    /// and each test's binary is linked from that one program; a project that does not check, or does not lower, is one
    /// failed result of its own name.
    /// </summary>
    public IReadOnlyList<Result> Run()
    {
        var project = Verbs.ProjectName(directory);
        var output = new StringWriter();
        var sink = new ErrorSink(stdlib.Tree.Map);
        CheckedProject? checkedProject = null;
        IrProgram? lir = null;
        Failures.Guard(false, output, sink, () =>
        {
            checkedProject = Loaded(sink);
            lir = checkedProject is null ? null : Compilation.Check(checkedProject);
            return lir is null ? null : 0;
        });
        if (checkedProject is null || lir is null)
        {
            return [new Result(project, [$"the project does not check:\n{output}".TrimEnd('\n')])];
        }

        var results = new List<Result>();
        foreach (var test in checkedProject.Tests)
        {
            results.Add(Ran(project, checkedProject, lir, test));
        }

        return results;
    }

    /// <summary>The project, loaded and checked into <paramref name="sink"/>; null when it is refused.</summary>
    private CheckedProject? Loaded(ErrorSink sink)
    {
        var loaded = Project.Load(directory, stdlib, sink, PhaseClock.Unmeasured);
        if (loaded is null)
        {
            return null;
        }

        return CheckedProject.Load(loaded, stdlib);
    }

    /// <summary>The run of <paramref name="test"/>, linked from <paramref name="lir"/>, the one program of <paramref name="checkedProject"/>, and inspected.</summary>
    private Result Ran(string project, CheckedProject checkedProject, IrProgram lir, HirFn test)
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

            inspection = StackInspector.Inspect(binary, toolchain.Scratch, [], null);
            return 0;
        });
        if (status != 0 || inspection is null)
        {
            return new Result(name, [$"the test does not run:\n{output}".TrimEnd('\n')]);
        }

        return new Result(name, Failed(inspection));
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
