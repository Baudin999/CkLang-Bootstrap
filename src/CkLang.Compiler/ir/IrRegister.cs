namespace CkLang.Compiler.Ir;

/// <summary>
/// The x86-64 registers LIR names. A slot may live in one of the six word registers every call the program makes
/// preserves, <see cref="IrRegisters.Words"/>, or in one of the float registers %xmm8 to %xmm15,
/// <see cref="IrRegisters.Floats"/>. No call ever clobbers a slot: a function of the program saves each register its
/// slots take on entry and restores it before it returns, the float ones as the ckc convention requires, since System V
/// preserves no float register. A call into the crt preserves the word ones as System V requires and may clobber every
/// other register: `ck_syscall` writes %rax, the argument registers and %r10, and its `syscall` instruction clobbers
/// %rcx and %r11. A raise's call never returns, and a Floor leaf's syscall returns to slots it left whole, since it
/// clobbers only %rax, the argument registers, %r10, %rcx and %r11, and no slot takes any of them. %rax, %rcx, %rdx,
/// %rsi, %rdi and %xmm0 to %xmm7 are the scratch of the instructions the lowering into LIR selects, which no slot takes,
/// and %rsp holds the frame's base.
/// </summary>
public enum IrRegister
{
    Rax,
    Rcx,
    Rdx,
    Rbx,
    Rsp,
    Rbp,
    Rsi,
    Rdi,
    R8,
    R9,
    R12,
    R13,
    R14,
    R15,
    Xmm0,
    Xmm1,
    Xmm2,
    Xmm3,
    Xmm4,
    Xmm5,
    Xmm6,
    Xmm7,
    Xmm8,
    Xmm9,
    Xmm10,
    Xmm11,
    Xmm12,
    Xmm13,
    Xmm14,
    Xmm15,
}
