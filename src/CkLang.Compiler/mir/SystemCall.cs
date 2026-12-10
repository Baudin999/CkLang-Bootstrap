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

    /// <summary>
    /// The Floor leaf `stdin`: reads at most the count of bytes, its second operand, from the program's standard input
    /// into the address, its first, and answers how many it read: 0 at the end of the input, and below 0 when the
    /// kernel refuses the read.
    /// </summary>
    ReadStandardInput,
}
