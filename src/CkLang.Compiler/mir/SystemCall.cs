namespace CkLang.Compiler.Mir;

/// <summary>
/// The call of the kernel a <see cref="MirSystemCall"/> makes for a Floor leaf. A path is the address of its bytes, which
/// end at a 0 byte; a descriptor is the word an open answered.
/// </summary>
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

    /// <summary>Opens the file at the path, its one operand, to read it, and answers its descriptor.</summary>
    OpenToRead,

    /// <summary>
    /// Opens the file at the path, its one operand, to write it from its start, creating it when it is missing and
    /// emptying it when it is not, and answers its descriptor.
    /// </summary>
    OpenToWrite,

    /// <summary>
    /// Opens the file at the path, its one operand, to write it after its bytes, creating it when it is missing, and
    /// answers its descriptor.
    /// </summary>
    OpenToAppend,

    /// <summary>
    /// Reads at most the count of bytes, its third operand, of the file of the descriptor, its first, from the file's
    /// start, into the address, its second, and answers how many it read.
    /// </summary>
    ReadFromStart,

    /// <summary>
    /// Writes the count of bytes, its third operand, from the address, its second, into the file of the descriptor, its
    /// first, and answers how many it wrote.
    /// </summary>
    WriteBytes,

    /// <summary>Answers the bytes the file of the descriptor, its one operand, holds.</summary>
    MeasureFile,

    /// <summary>Closes the descriptor, its one operand.</summary>
    Close,

    /// <summary>Removes the file at the path, its one operand.</summary>
    RemoveFile,

    /// <summary>Opens the directory at the path, its one operand, to read its entries, and answers its descriptor.</summary>
    OpenDirectory,

    /// <summary>
    /// Reads the next entries of the directory of the descriptor, its first operand, into the address, its second, at
    /// most the count of bytes, its third, as Linux lays them out, and answers the bytes it wrote; 0 once none is left.
    /// </summary>
    ReadEntries,

    /// <summary>Moves the descriptor of a directory, its one operand, back to its first entry.</summary>
    RewindDirectory,

    /// <summary>Makes a directory at the path, its one operand.</summary>
    MakeDirectory,

    /// <summary>Removes the directory at the path, its one operand, which holds no entry.</summary>
    RemoveDirectory,

    /// <summary>The Floor leaf `epollCreate`: makes an epoll instance with the flags, its one operand, and answers its descriptor.</summary>
    EpollCreate,

    /// <summary>
    /// The Floor leaf `epollWatch`: adds the file of the descriptor, its second operand, to the files the epoll instance,
    /// its first, watches, for the events of the event at the address, its third, and answers 0, or below 0 when the
    /// kernel refuses.
    /// </summary>
    EpollWatch,

    /// <summary>
    /// The Floor leaf `epollWait`: waits at most the milliseconds, its third operand, for a file the epoll instance, its
    /// first, watches to be ready, writes its event at the address, its second, and answers 1, or 0 when none is ready.
    /// </summary>
    EpollWait,
}
