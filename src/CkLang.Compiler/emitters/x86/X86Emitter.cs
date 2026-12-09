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
    public static string RaiseSymbol(RaiseKind kind) => $".Lck_raise_{kind}";

    /// <summary>The assembly of <paramref name="program"/> with where each function lies in it, each function marked in <paramref name="sink"/> as the one worked on while it is written.</summary>
    public static EmittedAssembly Emit(IrProgram program, ErrorSink sink)
    {
        if (program.Roots is not [var root])
        {
            throw new InvalidOperationException($"compiler bug: a binary starts at one root, and this program has {program.Roots.Count}");
        }

        var writer = new AsmWriter();
        writer.Op(Text);
        writer.Op(Globl, IrTarget.EntrySymbol);
        sink.Within(root.Entry.Source, () => EmitFunction(writer, root.Entry));
        foreach (var function in program.Functions)
        {
            sink.Within(function.Source, () => EmitFunction(writer, function));
        }

        EmitRaises(writer, program.Raises);
        StaticData.Emit(writer, program.Statics);
        EmitStack(writer, root.Stack);
        FrameTable.Emit(writer, program);
        StateTable.Emit(writer, program);
        writer.Op(NonExecutableStack);
        return new EmittedAssembly(writer.ToString(), writer.Extents);
    }

    /// <summary>Each stub of <paramref name="raises"/>, at the label a raise of its kind jumps to, then its code.</summary>
    private static void EmitRaises(AsmWriter writer, IReadOnlyList<IrRaiseStub> raises)
    {
        foreach (var raise in raises)
        {
            var symbol = RaiseSymbol(raise.Kind);
            writer.Label(symbol);
            Print(writer, new FunctionLabels(symbol), raise.Code);
        }
    }

    /// <summary>The code of <paramref name="function"/>, one line of assembly for each line LIR selected, between the directives that give its extent.</summary>
    private static void EmitFunction(AsmWriter writer, IrFunction function)
    {
        writer.Function(Quoted(function.Symbol), () => Print(writer, new FunctionLabels(function.Symbol), function.Code));
    }

    private static void Print(AsmWriter writer, FunctionLabels labels, IReadOnlyList<IrMachine> code)
    {
        var printer = new MachinePrinter(writer, labels);
        foreach (var line in code)
        {
            line.Accept(printer);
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
