using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Writes a program that starts at one root as x86-64 assembly text for GNU `as`. The crt's `_start` maps and commits
/// the run's own stack, switches %rsp to its top, calls `ck_entry`, the root's entry, and passes its %rax to
/// exit_group. Every function keeps its values in its own frame on that stack. No CkLang function needs the stack
/// aligned past a word, so a frame is exactly its bytes; only the call into the crt aligns it. Beside the code it
/// prints the <see cref="FrameTable"/>, in a section the program never maps.
/// </summary>
public static class X86Emitter
{
    /// <summary>The exit status of an untrapped raise, the code the book names for it.</summary>
    public const int UntrappedRaiseStatus = 101;

    /// <summary>The exit status of a program the machine cannot give its stack, from the crt's `_start` before main runs.</summary>
    public const int NoStackStatus = 102;

    private const int ExitGroup = 231;

    public static string RaiseSymbol(RaiseKind kind) => $".Lck_raise_{kind}";

    /// <summary>The assembly of <paramref name="program"/>, each function marked in <paramref name="sink"/> as the one worked on while it is written.</summary>
    public static string Emit(IrProgram program, ErrorSink sink)
    {
        if (program.Roots is not [var root])
        {
            throw new InvalidOperationException($"compiler bug: a binary starts at one root, and this program has {program.Roots.Count}");
        }

        var writer = new AsmWriter();
        writer.Op(Text);
        writer.Op(Globl, EntrySymbol);
        var constants = new FloatConstants();
        sink.Within(root.Entry.Source, new FunctionEmitter(writer, root.Entry, constants).Emit);
        foreach (var function in program.Functions)
        {
            sink.Within(function.Source, new FunctionEmitter(writer, function, constants).Emit);
        }

        EmitRaises(writer);
        constants.Emit(writer);
        StaticData.Emit(writer, program.Statics);
        EmitStack(writer, root.Stack);
        FrameTable.Emit(writer, program);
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
            writer.Op(Call, IrTarget.SyscallSymbol);
            writer.Op(Hlt);
        }
    }

    /// <summary>
    /// The bytes of the program's own stack, as <paramref name="stack"/> says, as the absolute symbol the crt's `_start`
    /// reads to map and commit that stack before it calls `ck_entry`.
    /// </summary>
    private static void EmitStack(AsmWriter writer, IrStack stack)
    {
        writer.Op(Globl, StackBytesSymbol);
        writer.Op(SetSymbol, StackBytesSymbol, AsmWriter.Number(stack.Bytes));
    }
}
