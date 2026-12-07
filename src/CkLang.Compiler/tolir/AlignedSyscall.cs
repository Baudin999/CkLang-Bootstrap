using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.ToLir.MachineCode;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// A syscall a raise makes through the crt's `ck_syscall`, the one place a syscall is made: its log's write, or its
/// stub's exit_group. A raise never returns, so it aligns %rsp down to <see cref="IrTarget.StackAlignment"/> as the
/// call into the crt expects and gives nothing back. `ck_syscall` reads the syscall's number from %edi, its first
/// argument from %esi and any more from the registers after them, which the lines <c>rest</c> write.
/// </summary>
public static class AlignedSyscall
{
    /// <summary>The syscall <paramref name="number"/> on <paramref name="first"/>, then the arguments <paramref name="rest"/> writes, made on an aligned stack.</summary>
    public static void Select(MachineCode code, int number, long first, IReadOnlyList<IrMachine.Op> rest)
    {
        code.Op(IrOpcode.And, Immediate(-IrTarget.StackAlignment), Quad(IrRegister.Rsp));
        code.Op(IrOpcode.Mov, Immediate(number), Named(IrRegister.Rdi, Word.HalfBits));
        code.Op(IrOpcode.Mov, Immediate(first), Named(IrRegister.Rsi, Word.HalfBits));
        foreach (var line in rest)
        {
            code.Op(line.Opcode, [.. line.Operands]);
        }

        code.Call(IrTarget.SyscallSymbol);
    }
}
