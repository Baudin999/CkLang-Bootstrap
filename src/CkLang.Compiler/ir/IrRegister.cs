namespace CkLang.Compiler.Ir;

/// <summary>
/// The x86-64 registers a slot may live in: the six that every call the program makes preserves, so no call ever
/// clobbers a slot. A function of the program saves each one its slots take on entry and restores it before it returns.
/// A call into the crt preserves them as the System V convention requires and may clobber every other register:
/// `ck_syscall` writes %rax, the argument registers and %r10, and its `syscall` instruction clobbers %rcx and %r11. %rax
/// and the argument registers are also the emitter's scratch.
/// </summary>
public enum IrRegister
{
    Rbx,
    Rbp,
    R12,
    R13,
    R14,
    R15,
}
