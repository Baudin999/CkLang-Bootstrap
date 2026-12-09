using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Prints the table that says where each state of the program lies, which the inspector of a compiler test reads, in
/// the section <see cref="StatesSection"/>. For each state, in order: its name, as `.asciz`; the address of its static
/// object and its bytes; and the count of its written runs, the bytes the object holds before the run starts, each as
/// its offset and its bytes. Every number is a `.quad`. A byte no run names is one the run has yet to write. Like
/// <see cref="FrameTable"/> it says where to look, never what to find, and it takes no byte of the program's memory.
/// </summary>
public static class StateTable
{
    public static void Emit(AsmWriter writer, IrProgram program)
    {
        writer.Op(SectionDirective, StatesSection, NotAllocated, Progbits);
        foreach (var state in program.Statics)
        {
            if (state.State is not { } name)
            {
                continue;
            }

            writer.Op(Asciz, AsmWriter.Text(name));
            writer.Op(QuadData, Quoted(state.Symbol));
            writer.Op(QuadData, AsmWriter.Number(state.Size));
            writer.Op(QuadData, AsmWriter.Number(state.Runs.Count));
            foreach (var run in state.Runs)
            {
                writer.Op(QuadData, AsmWriter.Number(run.Offset), AsmWriter.Number(run.Bytes));
            }
        }
    }
}
