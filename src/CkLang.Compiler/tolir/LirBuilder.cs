using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Lowers a MIR program to LIR, one function at a time and each block to the block of its number. Every local of a
/// function becomes the slot of its number in the function's frame, at the offset the MIR placed it.
/// </summary>
public static class LirBuilder
{
    public static IrProgram Lower(MirProgram program) => new([.. program.Functions.Select(Lower)], program.EntrySymbol);

    private static IrFunction Lower(MirFunction function)
    {
        var frame = new IrFrame(function.FrameBytes, [.. function.Locals.Select(local => local.Offset)]);
        return new IrFunction(function.Symbol, frame, [.. function.Parameters.Select(OperandLowering.Slot)], [.. function.Blocks.Select((block, index) => new IrBlock(
            TerminatorLowering.Instance.Label(new MirBlockId(index)),
            [.. block.Statements.Select(statement => statement.Accept(StatementLowering.Instance))],
            block.Terminator.Accept(TerminatorLowering.Instance)))]);
    }
}
