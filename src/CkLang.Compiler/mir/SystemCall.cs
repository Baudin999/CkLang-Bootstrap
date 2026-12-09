namespace CkLang.Compiler.Mir;

/// <summary>The call of the kernel a <see cref="MirSystemCall"/> makes for a Floor leaf.</summary>
public enum SystemCall
{
    /// <summary>
    /// The Floor leaf `stdout`: writes the count of bytes, its second operand, from the address, its first, to the
    /// program's standard output.
    /// </summary>
    WriteStandardOutput,

    /// <summary>The Floor leaf `monotonic`: writes the monotonic clock's time now at the address, its one operand.</summary>
    ReadClock,

    /// <summary>The Floor leaf `sleepUntil`: waits until the monotonic clock reaches the time at the address, its one operand.</summary>
    SleepUntil,
}
