using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Lowers a MIR program to LIR, one function at a time and each block to the block of its number. Every function takes
/// the symbol of its name, and every local of a function becomes the slot of its number in the function's frame, at the
/// offset the MIR placed it.
/// </summary>
public static class LirBuilder
{
    public static IrProgram Lower(MirProgram program)
    {
        var symbols = program.Functions.Select(function => FunctionSymbols.Of(function.Name)).ToList();
        var terminators = new TerminatorLowering(symbols);
        return new([.. program.Functions.Select((function, index) => Lower(function, symbols[index], terminators))], symbols[program.Entry.Index]);
    }

    private static IrFunction Lower(MirFunction function, string symbol, TerminatorLowering terminators)
    {
        var frame = new IrFrame(function.FrameBytes, [.. function.Locals.Select(local => local.Offset)]);
        return new IrFunction(symbol, frame, [.. function.Parameters.Select(OperandLowering.Slot)], [.. function.Blocks.Select((block, index) => new IrBlock(
            terminators.Label(new MirBlockId(index)),
            [.. block.Statements.Select(statement => statement.Accept(StatementLowering.Instance))],
            block.Terminator.Accept(terminators)))]);
    }
}
