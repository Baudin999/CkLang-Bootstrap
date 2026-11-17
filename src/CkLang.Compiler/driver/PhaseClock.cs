namespace CkLang.Compiler.Driver;

/// <summary>
/// The one owner of the clock of a compile. The driver runs each phase through <see cref="Measure{T}"/>, which records
/// how long it took, in the order the phases ran. The time comes from a <see cref="TimeProvider"/>, so a test reads a
/// clock of its own. A compile handed no clock runs on <see cref="Unmeasured"/>, which records nothing.
/// </summary>
public sealed class PhaseClock
{
    private readonly List<PhaseTime> _phases = [];
    private readonly bool _records;

    public PhaseClock(TimeProvider time)
        : this(time, true)
    {
    }

    private PhaseClock(TimeProvider time, bool records)
    {
        Time = time;
        _records = records;
    }

    /// <summary>A clock that records no phase: what a compile runs on when nobody asked to see its time.</summary>
    public static PhaseClock Unmeasured { get; } = new(TimeProvider.System, false);

    /// <summary>The source of every timestamp this clock takes.</summary>
    public TimeProvider Time { get; }

    /// <summary>The phases that ran, in order.</summary>
    public IReadOnlyList<PhaseTime> Phases => _phases;

    /// <summary>Runs <paramref name="work"/> and records how long it took as <paramref name="phase"/>; a phase that throws is recorded too.</summary>
    public T Measure<T>(string phase, Func<T> work)
    {
        var started = Time.GetTimestamp();
        try
        {
            return work();
        }
        finally
        {
            if (_records)
            {
                _phases.Add(new PhaseTime(phase, Time.GetElapsedTime(started)));
            }
        }
    }
}
