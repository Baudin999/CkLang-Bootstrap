namespace CkLang.Compiler.Ir;

/// <summary>
/// The facts of the target, x86-64 Linux, that the stack a program needs is counted in. They are the machine's, never
/// the language's, so they live here in LIR: the lowering into LIR counts the stack by them where it lays out the
/// frames, and the emitter writes the code they describe.
/// </summary>
public static class IrTarget
{
    /// <summary>The bytes a `push` or a `call` takes on the stack: one 64-bit word.</summary>
    public const int StackWord = 8;

    /// <summary>
    /// The words of a call the argument registers carry, the first six. A call passes every word it declares: the
    /// words past them go on the stack, a <see cref="StackWord"/> each.
    /// </summary>
    public const int ArgumentRegisters = 6;

    /// <summary>
    /// The bytes %rsp is aligned to at the top of the program's stack, where `_start` switches to it, as Linux aligns
    /// the stack it hands to `_start`, and before every call into the crt.
    /// </summary>
    public const int StackAlignment = 16;

    /// <summary>The bytes the program takes on the stack before its entry runs: the return address `_start`'s call into `ck_entry` pushes.</summary>
    public const int EntryBytes = StackWord;

    /// <summary>
    /// The most bytes a raise takes on the stack past the frame it jumps from: its stub aligns %rsp down to
    /// <see cref="StackAlignment"/>, by at most 15 bytes since a frame is exactly its bytes, and its call into the crt
    /// pushes the return address. `ck_syscall` pushes nothing.
    /// </summary>
    public const int RaiseBytes = StackAlignment - 1 + StackWord;

    /// <summary>
    /// The most bytes a program's stack can take: 2^47, the user address space of x86-64 Linux with four-level paging,
    /// the most any process can ever map. A stack past it can never be reserved on any machine, so the lowering into LIR
    /// refuses the program at compile time. A stack up to it is reserved as zero-filled memory the binary declares, as
    /// `.bss` is, which the kernel maps lazily, so its unused pages cost nothing; a machine that cannot grant it fails
    /// the program at load, before any of its code runs, never with an overflow mid-run. No smaller number is a limit
    /// of the target, so none is used.
    /// </summary>
    public const long MostStackBytes = 1L << 47;
}
