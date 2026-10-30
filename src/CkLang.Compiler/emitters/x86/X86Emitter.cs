using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Writes a program as x86-64 assembly text for GNU `as`. The crt's `_start` switches %rsp to the top of the program's
/// own stack, calls `ck_entry` and passes its %rax to exit_group, so `ck_entry` calls the program entry and returns its
/// value. Every function keeps its values in its own frame on that stack. No CkLang function needs the stack aligned
/// past a word, so a frame is exactly its bytes; only the call into the crt aligns it.
/// </summary>
public static class X86Emitter
{
    /// <summary>The exit status of an untrapped raise, the code the book names for it.</summary>
    public const int UntrappedRaiseStatus = 101;

    private const int ExitGroup = 231;

    public static string RaiseSymbol(RaiseKind kind) => $".Lck_raise_{kind}";

    /// <summary>The assembly of <paramref name="program"/>, each function marked in <paramref name="sink"/> as the one worked on while it is written.</summary>
    public static string Emit(IrProgram program, ErrorSink sink)
    {
        var writer = new AsmWriter();
        writer.Op(Text);
        writer.Op(Globl, EntrySymbol);
        writer.Function(EntrySymbol, () =>
        {
            writer.Op(Call, Quoted(program.EntrySymbol));
            writer.Op(Ret);
        });
        foreach (var function in program.Functions)
        {
            sink.Within(function.Source, new FunctionEmitter(writer, function).Emit);
        }

        EmitRaises(writer);
        EmitStack(writer, program.Stack);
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

    /// <summary>
    /// The program's own stack, as <paramref name="stack"/> says: zero-filled bytes in `.bss`, which the binary declares
    /// and the kernel maps as they are touched, its top on the target's stack alignment, with the bytes below the region
    /// that put it there, and the symbol of its top, which the crt's `_start` switches %rsp to.
    /// </summary>
    private static void EmitStack(AsmWriter writer, IrStack stack)
    {
        writer.Op(Bss);
        writer.Op(Balign, AsmWriter.Number(IrTarget.StackAlignment));
        if (stack.Below > 0)
        {
            writer.Op(Skip, AsmWriter.Number(stack.Below));
        }

        writer.Region(StackSymbol, stack.Bytes);
        writer.Op(Globl, StackTopSymbol);
        writer.Label(StackTopSymbol);
    }
}
