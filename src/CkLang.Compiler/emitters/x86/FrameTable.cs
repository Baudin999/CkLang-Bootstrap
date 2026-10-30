using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Prints the table that says where each named local of the program lives, which the inspector of a compiler test
/// reads, in the section <see cref="FramesSection"/>. For each function, in order: its label, as `.asciz`; the address
/// of its entry code point; the count of its returns and the address of each one's code point; the bytes from its
/// frame's base to its incoming area, <see cref="IrFrame.StackBytes"/>; and the count of its homes, each as the source
/// id of its local, the offset of its home from the frame's base, the bytes it takes, and its type as the source writes
/// it, as `.asciz`. Every number is a `.quad`. It prints only what the LIR gives it.
///
/// Why the table cannot change what the program does. The section is flagged with no `a`, so it is not allocated: the
/// linker puts it in no loadable segment, the loader never maps it, and no address of the program's code or data
/// moves for it. The program cannot read a byte of it, since no byte of it is in its memory. The code points it names
/// are labels, which take no byte of the code, so no instruction is added or moved. The linker resolves each address
/// the table names into the table alone.
/// </summary>
public static class FrameTable
{
    private const string Quad = ".quad";
    private const string Asciz = ".asciz";
    private const string Section = ".section";
    private const string NotAllocated = "\"\"";
    private const string Bits = "@progbits";

    public static void Emit(AsmWriter writer, IrProgram program)
    {
        writer.Op(Section, FramesSection, NotAllocated, Bits);
        foreach (var function in program.Functions)
        {
            var labels = new FunctionLabels(function.Symbol);
            var frame = function.Frame;
            writer.Op(Asciz, Literal(function.Label));
            writer.Op(Quad, labels.Of(IrFunction.Entry));
            writer.Op(Quad, AsmWriter.Number(function.Returns.Count));
            foreach (var point in function.Returns)
            {
                writer.Op(Quad, labels.Of(point));
            }

            writer.Op(Quad, AsmWriter.Number(frame.StackBytes));
            writer.Op(Quad, AsmWriter.Number(frame.Homes.Count));
            foreach (var home in frame.Homes)
            {
                writer.Op(Quad, AsmWriter.Number(home.Local.Index), AsmWriter.Number(frame.Home(home.Slot)), AsmWriter.Number(home.Bytes));
                writer.Op(Asciz, Literal(home.Written));
            }
        }
    }

    /// <summary><paramref name="text"/> as an assembler string, its backslashes and quotes escaped.</summary>
    private static string Literal(string text) => $"\"{text.Replace("\\", "\\\\", StringComparison.Ordinal).Replace("\"", "\\\"", StringComparison.Ordinal)}\"";
}
