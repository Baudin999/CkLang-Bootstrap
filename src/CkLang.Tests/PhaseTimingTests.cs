using CkLang.CLI;
using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;

namespace CkLang.Tests;

/// <summary>The shape of the phase report: which phases a compile records and how the table lays them out. No real millisecond takes part.</summary>
public sealed class PhaseTimingTests
{
    private static readonly TimeSpan Step = TimeSpan.FromMilliseconds(5);

    [Fact]
    public void A_clock_records_each_phase_in_the_order_it_ran()
    {
        var clock = new PhaseClock(new SteppingTime(Step));

        clock.Measure("first", () => 1);
        clock.Measure("second", () => 2);

        Assert.Equal([new PhaseTime("first", Step), new PhaseTime("second", Step)], clock.Phases);
    }

    [Fact]
    public void An_unmeasured_clock_records_nothing()
    {
        var result = PhaseClock.Unmeasured.Measure("first", () => 7);

        Assert.Equal(7, result);
        Assert.Empty(PhaseClock.Unmeasured.Phases);
    }

    [Fact]
    public void A_check_of_the_fib_program_records_every_phase_up_to_the_lir()
    {
        var clock = new PhaseClock(new SteppingTime(Step));
        var sink = new ErrorSink(new SourceMap());
        var root = Root();

        var stdlib = Stdlib.Load(Path.Combine(root, "tests", "stdlib"), sink, clock)!;
        var project = Project.Load(Path.Combine(root, "tests", "corpus", "fib"), stdlib, sink, clock)!;
        var checkedProject = CheckedProject.Load(project, stdlib)!;
        Compilation.Check(checkedProject);

        Assert.False(sink.Failed);
        Assert.Equal(
            [PhaseNames.Stdlib, PhaseNames.ParseProject, PhaseNames.BuildHir, PhaseNames.Resolve, PhaseNames.Check, PhaseNames.Mir, PhaseNames.Proofs, PhaseNames.Lir],
            clock.Phases.Select(phase => phase.Phase));
        Assert.All(clock.Phases, phase => Assert.Equal(Step, phase.Elapsed));
    }

    [Fact]
    public void The_table_shows_the_cold_and_the_warm_column_of_each_phase_then_the_total_and_the_run()
    {
        PhaseTime[] cold = [new("stdlib read and parse", TimeSpan.FromMilliseconds(30)), new("check", TimeSpan.FromMilliseconds(20))];
        PhaseTime[] warm = [new("stdlib read and parse", TimeSpan.FromMilliseconds(3)), new("check", TimeSpan.FromMilliseconds(2.5))];

        var table = PhaseReport.Table(TimeSpan.FromMilliseconds(45), cold, warm, TimeSpan.FromMilliseconds(1));

        Assert.Equal(
            """
            phase                      cold ms   warm ms
            process start to Main         45.0         -
            stdlib read and parse         30.0       3.0
            check                         20.0       2.5
            compile total                 50.0       5.5
            run                            1.0         -
            """.ReplaceLineEndings("\n"),
            table);
    }

    [Fact]
    public void A_phase_that_ran_twice_is_one_line_with_its_times_added()
    {
        PhaseTime[] cold = [new("project parse", TimeSpan.FromMilliseconds(2)), new("project parse", TimeSpan.FromMilliseconds(1))];

        var table = PhaseReport.Table(TimeSpan.Zero, cold, [], null);

        Assert.Contains("project parse                  3.0         -", table);
    }

    private static string Root()
    {
        var directory = new DirectoryInfo(AppContext.BaseDirectory);
        while (directory is not null && !Directory.Exists(Path.Combine(directory.FullName, "tests", "stdlib")))
        {
            directory = directory.Parent;
        }

        return directory?.FullName ?? throw new InvalidOperationException("no tests/stdlib above the test binary");
    }
}
