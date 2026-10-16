using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Writes a program as x86-64 assembly text for GNU `as`. The crt's `_start` calls `ck_entry` and passes its %rax to
/// exit_group, so `ck_entry` calls the program entry and returns its value. Every function keeps its values in its own
/// frame on the stack.
/// </summary>
public static class X86Emitter
{
    /// <summary>The exit status of an untrapped raise, the code the book names for it.</summary>
    public const int UntrappedRaiseStatus = 101;

    private const int ExitGroup = 231;

    /// <summary>`call` pushes 8 bytes; this restores 16-byte alignment around the call into the program.</summary>
    private const int CallAlignment = 8;

    public static string RaiseSymbol(RaiseKind kind) => $".Lck_raise_{kind}";

    public static string Emit(IrProgram program)
    {
        var writer = new AsmWriter();
        writer.Op(Text);
        writer.Op(Globl, EntrySymbol);
        writer.Function(EntrySymbol, () =>
        {
            writer.Op(Sub, AsmWriter.Immediate(CallAlignment), Rsp);
            writer.Op(Call, program.EntrySymbol);
            writer.Op(X86Names.Add, AsmWriter.Immediate(CallAlignment), Rsp);
            writer.Op(Ret);
        });
        foreach (var function in program.Functions)
        {
            new FunctionEmitter(writer, function).Emit();
        }

        EmitRaises(writer);
        writer.Op(NonExecutableStack);
        return writer.ToString();
    }

    /// <summary>
    /// One stub per raise kind. Nothing traps a raise yet, so each ends the process with the untrapped status through
    /// the crt's `ck_syscall`, the one place a syscall is made. A raise may leave a frame at any depth, so the stub aligns
    /// the stack for that call itself.
    /// </summary>
    private static void EmitRaises(AsmWriter writer)
    {
        foreach (var kind in Enum.GetValues<RaiseKind>())
        {
            writer.Label(RaiseSymbol(kind));
            writer.Op(And, AsmWriter.Immediate(StackAlignmentMask), Rsp);
            writer.Op(Mov, AsmWriter.Immediate(ExitGroup), Edi);
            writer.Op(Mov, AsmWriter.Immediate(UntrappedRaiseStatus), Esi);
            writer.Op(Call, SyscallSymbol);
            writer.Op(Hlt);
        }
    }
}
