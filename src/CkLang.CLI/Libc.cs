using System.Runtime.InteropServices;

namespace CkLang.CLI;

/// <summary>
/// The calls into the C library the stack inspector makes, and the Linux x86-64 numbers they take. Each answers as the
/// C function does: -1 with errno set, or for <see cref="PosixSpawn"/> the error number itself.
/// </summary>
internal static class Libc
{
    private const string Library = "libc";

    public const int PtraceCont = 7;
    public const int PtracePokeUser = 6;
    public const int PtraceGetRegs = 12;
    public const int PtraceSetRegs = 13;
    public const int PtraceGetSignalInfo = 0x4202;
    public const int PtraceSeize = 0x4206;
    public const int PtraceOptionTraceExec = 0x10;
    public const int PtraceOptionTraceExit = 0x40;
    public const int PtraceOptionExitKill = 0x100000;
    public const int PtraceEventExec = 4;
    public const int PtraceEventExit = 6;

    /// <summary>The offset of `u_debugreg` in the kernel's `struct user`, where POKEUSER writes a debug register.</summary>
    public const int DebugRegisters = 848;

    /// <summary>The words of `struct user_regs_struct` and the index of %rax, %rip and %rsp among them.</summary>
    public const int RegisterWords = 27;
    public const int Rax = 10;
    public const int Rip = 16;
    public const int Rsp = 19;

    /// <summary>The words of a `siginfo_t` and the index of a fault's address, `si_addr`, among them.</summary>
    public const int SignalInfoWords = 16;
    public const int FaultAddress = 2;

    /// <summary>waitpid's `__WALL`: wait for the child whatever kind it is, as a tracer must.</summary>
    public const int WaitAll = 0x40000000;

    public const int WriteOnly = 0x1;
    public const int Create = 0x40;
    public const int Truncate = 0x200;
    public const int CloseOnExec = 0x80000;
    public const int OwnerReadWrite = 0x180;
    public const int Kill = 9;
    public const int Trap = 5;
    public const int SegmentationFault = 11;
    public const int Interrupted = 4;

    /// <summary>The bytes of a `posix_spawn_file_actions_t`, 80 in glibc and in musl, with room to spare.</summary>
    public const int FileActionsBytes = 256;

    [DllImport(Library, EntryPoint = "ptrace", SetLastError = true)]
    public static extern long Ptrace(long request, int pid, nint address, nint data);

    [DllImport(Library, EntryPoint = "ptrace", SetLastError = true)]
    public static extern long Ptrace(long request, int pid, nint address, [Out] long[] data);

    /// <summary>A request that reads <paramref name="data"/>, as PTRACE_SETREGS reads the registers it writes.</summary>
    [DllImport(Library, EntryPoint = "ptrace", SetLastError = true)]
    public static extern long PtraceGiving(long request, int pid, nint address, [In] long[] data);

    [DllImport(Library, EntryPoint = "waitpid", SetLastError = true)]
    public static extern int WaitPid(int pid, out int status, int options);

    [DllImport(Library, EntryPoint = "kill", SetLastError = true)]
    public static extern int SendSignal(int pid, int signal);

    [DllImport(Library, EntryPoint = "pipe2", SetLastError = true)]
    public static extern int Pipe(int[] ends, int flags);

    [DllImport(Library, EntryPoint = "write", SetLastError = true)]
    public static extern nint Write(int descriptor, byte[] bytes, nint count);

    [DllImport(Library, EntryPoint = "close", SetLastError = true)]
    public static extern int Close(int descriptor);

    [DllImport(Library, EntryPoint = "realpath", SetLastError = true)]
    public static extern nint RealPath([MarshalAs(UnmanagedType.LPUTF8Str)] string path, nint resolved);

    [DllImport(Library, EntryPoint = "free")]
    public static extern void Free(nint memory);

    [DllImport(Library, EntryPoint = "posix_spawn")]
    public static extern int PosixSpawn(out int pid, [MarshalAs(UnmanagedType.LPUTF8Str)] string path, nint actions, nint attributes, nint[] arguments,
        nint[] environment);

    [DllImport(Library, EntryPoint = "posix_spawn_file_actions_init")]
    public static extern int FileActionsInit(nint actions);

    [DllImport(Library, EntryPoint = "posix_spawn_file_actions_destroy")]
    public static extern int FileActionsDestroy(nint actions);

    [DllImport(Library, EntryPoint = "posix_spawn_file_actions_adddup2")]
    public static extern int FileActionsDup(nint actions, int descriptor, int target);

    [DllImport(Library, EntryPoint = "posix_spawn_file_actions_addopen")]
    public static extern int FileActionsOpen(nint actions, int descriptor, [MarshalAs(UnmanagedType.LPUTF8Str)] string path, int flags, int mode);
}
