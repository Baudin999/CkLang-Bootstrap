namespace CkLang.Compiler.Ir;

/// <summary>
/// The x86-64 registers a slot may live in. %rax and the argument registers of the calling convention are the
/// emitter's scratch, so a slot takes one of the other eight, in this order. A function saves each one its slots take
/// on entry and restores it before it returns, so every slot of its caller keeps its value across the call.
/// </summary>
public enum IrRegister
{
    Rbx,
    Rbp,
    R10,
    R11,
    R12,
    R13,
    R14,
    R15,
}
