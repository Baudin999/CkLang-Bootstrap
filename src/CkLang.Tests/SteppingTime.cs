namespace CkLang.Tests;

/// <summary>A clock that moves by one fixed step at every timestamp read, so a phase that reads it twice takes exactly one step.</summary>
public sealed class SteppingTime(TimeSpan step) : TimeProvider
{
    private const long TicksPerSecond = 1000;

    private long _now;

    public override long TimestampFrequency => TicksPerSecond;

    public override long GetTimestamp()
    {
        _now += (long)step.TotalMilliseconds;
        return _now;
    }
}
