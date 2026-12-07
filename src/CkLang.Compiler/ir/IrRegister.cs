namespace CkLang.Compiler.Ir;

/// <summary>
/// The x86-64 registers a slot may live in: the six word registers that every call the program makes preserves, then
/// the eight float registers %xmm8 to %xmm15, which a float slot takes. No call ever clobbers a slot: a function of the
/// program saves each register its slots take on entry and restores it before it returns, the float ones as the ckc
/// convention requires, since System V preserves no float register. A call into the crt preserves the word ones as
/// System V requires and may clobber every other register: `ck_syscall` writes %rax, the argument registers and %r10,
/// and its `syscall` instruction clobbers %rcx and %r11. A raise's call never returns, and a write's to stdout returns
/// to slots it left whole, since it clobbers only %rax, the argument registers, %r10, %rcx and %r11, and no slot takes
/// any of them. %rax and the argument registers are also the scratch: those LIR names, <see cref="IrWordRegister"/>,
/// and those the emitter goes through. %xmm0 to %xmm7 are the float registers LIR names as
/// <see cref="IrFloatRegister"/>, which no slot takes.
/// </summary>
public enum IrRegister
{
    Rbx,
    Rbp,
    R12,
    R13,
    R14,
    R15,
    Xmm8,
    Xmm9,
    Xmm10,
    Xmm11,
    Xmm12,
    Xmm13,
    Xmm14,
    Xmm15,
}
