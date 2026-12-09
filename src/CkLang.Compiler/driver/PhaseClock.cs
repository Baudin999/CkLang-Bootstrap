namespace CkLang.Compiler.Driver;

/// <summary>
/// The one owner of the clock of a compile. The driver runs each phase through <see cref="Measure{T}"/>, which records
/// how long it took, in the order the phases ran. The time comes from a <see cref="TimeProvider"/>, so a test reads a
/// clock of its own, and nothing else reads the provider. A compile nobody asked to time runs on
/// <see cref="Unmeasured"/>, which records nothing.
/// </summary>
public sealed class PhaseClock
{
    private readonly List<PhaseTime> _phases = [];
    private readonly TimeProvider _time;
    private readonly bool _records;

    public PhaseClock(TimeProvider time)
        : this(time, true)
    {
    }

    private PhaseClock(TimeProvider time, bool records)
    {
        _time = time;
        _records = records;
    }

    /// <summary>A clock that records no phase: what a compile runs on when nobody asked to see its time.</summary>
    public static PhaseClock Unmeasured { get; } = new(TimeProvider.System, false);

    /// <summary>A clock of its own that records each phase when <paramref name="measures"/>, and else <see cref="Unmeasured"/>.</summary>
    public static PhaseClock For(bool measures)
    {
        if (measures)
        {
            return new PhaseClock(TimeProvider.System);
        }

        return Unmeasured;
    }

    /// <summary>The phases that ran, in order.</summary>
    public IReadOnlyList<PhaseTime> Phases => _phases;

    /// <summary>Runs <paramref name="work"/> and records how long it took as <paramref name="phase"/>; a phase that throws is recorded too.</summary>
    public T Measure<T>(string phase, Func<T> work)
    {
        var started = _time.GetTimestamp();
        try
        {
            return work();
        }
        finally
        {
            if (_records)
            {
                _phases.Add(new PhaseTime(phase, _time.GetElapsedTime(started)));
            }
        }
    }

    /// <summary>Runs <paramref name="work"/> and records how long it took as <paramref name="phase"/>.</summary>
    public void Measure(string phase, Action work) =>
        Measure(phase, () =>
        {
            work();
            return 0;
        });

    /// <summary>What <paramref name="work"/> answers and how long it took, recorded as no phase: for a step that is no part of the compile.</summary>
    public (T Result, TimeSpan Elapsed) Timed<T>(Func<T> work)
    {
        var started = _time.GetTimestamp();
        var result = work();
        return (result, _time.GetElapsedTime(started));
    }
}
