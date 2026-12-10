using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// The facts of the target, x86-64 Linux: its calling convention, and the facts the stack a program needs is counted in
/// and its calls into the crt make. They are the machine's, never the language's, so they live here in LIR: the
/// lowering into LIR selects its instructions and counts the stack by them, and the emitter prints the code they
/// describe.
/// </summary>
public static class IrTarget
{
    /// <summary>
    /// The words of a call the argument registers carry, the first six. A call passes every word it declares: the
    /// words past them go on the stack, a word, <see cref="Word.Bytes"/>, each.
    /// </summary>
    public const int ArgumentRegisters = 6;

    /// <summary>
    /// The floats of a call the float argument registers carry, the first eight, apart from its words. A call passes
    /// every float it declares: the floats past them go on the stack, a word, <see cref="Word.Bytes"/>, each, among its words.
    /// </summary>
    public const int FloatArgumentRegisters = 8;

    /// <summary>
    /// The bytes %rsp is aligned to at the top of the program's stack, where `_start` switches to it, as Linux aligns
    /// the stack it hands to `_start`, and before a raise's call into the crt.
    /// </summary>
    public const int StackAlignment = 16;

    /// <summary>The bytes of a cache line, which the machine moves between its cores as one.</summary>
    public const int CacheLineBytes = 64;

    /// <summary>The function the crt's `_start` calls once the run's stack is mapped, the entry of the run's root.</summary>
    public const string EntrySymbol = "ck_entry";

    /// <summary>
    /// The crt's one syscall trampoline, the one place a syscall is made. It reads its arguments from registers and
    /// pushes nothing, so a call into it needs no alignment of the stack and takes the return address alone past the
    /// caller's frame.
    /// </summary>
    public const string SyscallSymbol = "ck_syscall";

    /// <summary>The number of Linux's read, which the Floor leaf `stdin` makes.</summary>
    public const int ReadCall = 0;

    /// <summary>The number of Linux's write, which `ck_syscall` makes with its first argument.</summary>
    public const int WriteCall = 1;

    /// <summary>The number of Linux's exit_group, which a raise's stub makes through `ck_syscall` to end the process.</summary>
    public const int ExitGroupCall = 231;

    /// <summary>The number of Linux's clock_gettime, which the Floor leaf `monotonic` makes.</summary>
    public const int ClockGetTimeCall = 228;

    /// <summary>The number of Linux's clock_nanosleep, which the Floor leaf `sleepUntil` makes.</summary>
    public const int ClockSleepCall = 230;

    /// <summary>The number of Linux's epoll_wait, which the Floor leaf `epollWait` makes.</summary>
    public const int EpollWaitCall = 232;

    /// <summary>The number of Linux's epoll_ctl, which the Floor leaf `epollWatch` makes.</summary>
    public const int EpollControlCall = 233;

    /// <summary>The number of Linux's epoll_create1, which the Floor leaf `epollCreate` makes.</summary>
    public const int EpollCreateCall = 291;

    /// <summary>Linux's EPOLL_CTL_ADD, the operation of epoll_ctl that adds a file to the files an epoll instance watches.</summary>
    public const int EpollAdd = 1;

    /// <summary>The events one call of epoll_wait writes at most: the one a Floor leaf `epollWait` is given room for.</summary>
    public const int EpollEvents = 1;

    /// <summary>Linux's CLOCK_MONOTONIC, the clock the Floor's clock leaves read and wait on.</summary>
    public const int MonotonicClock = 1;

    /// <summary>Linux's TIMER_ABSTIME, the flag that has clock_nanosleep wait until a time on the clock, not for a span.</summary>
    public const int AbsoluteTime = 1;

    /// <summary>The file descriptor of stdin, which the Floor leaf `stdin` reads from.</summary>
    public const int StandardInput = 0;

    /// <summary>The numbers of Linux's open, close, pread64, lseek, getdents64, unlink, mkdir and rmdir, which the file leaves make.</summary>
    public const int OpenCall = 2;

    public const int CloseCall = 3;

    public const int ReadAtCall = 17;

    public const int SeekCall = 8;

    public const int EntriesCall = 217;

    public const int UnlinkCall = 87;

    public const int MakeDirectoryCall = 83;

    public const int RemoveDirectoryCall = 84;

    /// <summary>The flags of an open: to read, to write, to create a missing file, to empty one, to append, and to close on exec.</summary>
    public const int OpenReadOnly = 0;

    public const int OpenWriteOnly = 0x1;

    public const int OpenCreate = 0x40;

    public const int OpenTruncate = 0x200;

    public const int OpenAppend = 0x400;

    public const int OpenDirectory = 0x10000;

    public const int OpenCloseOnExec = 0x80000;

    /// <summary>
    /// The permissions a file a leaf creates asks for, read and write for all, and a directory, read, write and search for
    /// all; the process's umask takes away what it masks.
    /// </summary>
    public const int FileMode = 0x1B6;

    public const int DirectoryMode = 0x1FF;

    /// <summary>Linux's SEEK_SET, which moves to an offset from the start, and SEEK_END, which has lseek answer the bytes of the file.</summary>
    public const int SeekFromStart = 0;

    public const int SeekFromEnd = 2;

    /// <summary>Where, in the record Linux's getdents64 writes for an entry, linux_dirent64, its span, a u16, and its name lie.</summary>
    public const int EntrySpanAt = 16;

    public const int EntryNameAt = 19;

    public static readonly IntegerFormat EntrySpanFormat = new(16, Signed: false);

    /// <summary>
    /// The greatest error number a syscall answers, negated: Linux answers a failure as a word from -4095 to -1, and any
    /// other word is no failure.
    /// </summary>
    public const int MostErrorNumber = 4095;

    /// <summary>The error numbers of the failures a file leaf names, as Linux on x86-64 numbers them.</summary>
    public const int NoEntryError = 2;

    public const int NotDirectoryError = 20;

    public const int IsDirectoryError = 21;

    public const int DeniedError = 13;

    public const int NotPermittedError = 1;

    public const int ReadOnlyError = 30;

    public const int BusyError = 16;

    public const int ExistsError = 17;

    public const int NotEmptyError = 39;

    /// <summary>The file descriptor of stdout, which the Floor leaf `stdout` writes to.</summary>
    public const int StandardOutput = 1;

    /// <summary>The file descriptor of stderr, which a raise's log is written to.</summary>
    public const int StandardError = 2;

    /// <summary>
    /// The most bytes a raise takes on the stack past the frame it jumps from: its stub aligns %rsp down to
    /// <see cref="StackAlignment"/>, by at most 15 bytes since a frame is exactly its bytes, and its call into the crt
    /// pushes the return address. `ck_syscall` pushes nothing.
    /// </summary>
    public const int RaiseBytes = StackAlignment - 1 + Word.Bytes;

    /// <summary>
    /// The most bytes a syscall a Floor leaf makes, a write to stdout, a call of the clock, a read or an epoll call, takes on the stack past the
    /// frame it is made from: its call into the crt pushes the return address, unaligned, and `ck_syscall` pushes
    /// nothing.
    /// </summary>
    public const int SyscallBytes = Word.Bytes;

    /// <summary>
    /// The most bytes any call into the crt takes on the stack past the frame it is made from, a raise's or a Floor
    /// leaf's syscall. No frame of a chain lies deeper than the deepest, so the stack reserves them once, past it.
    /// </summary>
    public const int CrtBytes = RaiseBytes > SyscallBytes ? RaiseBytes : SyscallBytes;

    /// <summary>
    /// The most bytes a program's stack can take: 2^47, the user address space of x86-64 Linux with four-level paging,
    /// the most any process can ever map. A stack past it can never be mapped on any machine, so the lowering into LIR
    /// refuses the program at compile time. A stack up to it the crt's `_start` maps and commits, every page backed,
    /// before the program's first line runs; a machine that cannot give it ends the program there with the crt's own
    /// status, never with an overflow mid-run. No smaller number limits the stack as a whole, so none is used; each frame
    /// on it is held to <see cref="Reach"/>.
    /// </summary>
    public const long MostStackBytes = 1L << 47;

    /// <summary>
    /// The most bytes a value or a frame takes: 2^31 - 1, the most a signed 32-bit displacement reaches from its base
    /// register and a 32-bit immediate counts. Every byte of a frame is addressed from %rsp, and every byte of a value
    /// from the address of its start, through such a displacement, and a frame's bytes and a copy's are such
    /// immediates. A value or a frame past it cannot be addressed, so the lowering into LIR refuses the program at
    /// compile time.
    /// </summary>
    public const int Reach = int.MaxValue;
}
