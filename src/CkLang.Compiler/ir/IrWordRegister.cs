namespace CkLang.Compiler.Ir;

/// <summary>
/// The word registers an instruction of LIR names by itself, the scratch of the instructions the lowering into LIR
/// selects for a copy, a zeroing and a scan of bits. No slot lives in one, so no slot's value is held in one, and a
/// value an instruction leaves in one lives until the next instruction that writes it. %rsi and %rdx are also where the
/// address of a location goes through, <see cref="IrRegisters.AddressBase"/> and <see cref="IrRegisters.AddressIndex"/>,
/// so an instruction that reads a location may write them first.
/// </summary>
public enum IrWordRegister
{
    Rax,
    Rcx,
    Rdx,
    Rsi,
    Rdi,
}
