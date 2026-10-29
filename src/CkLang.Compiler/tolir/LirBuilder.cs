using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Lowers a MIR program to LIR, one function at a time and each block to the block of its number. Every function takes
/// the symbol of its name, and every local of a function becomes the slot of its number in the function's frame, which
/// the lowering lays out by the layout layer's answers for the program's types.
/// </summary>
public static class LirBuilder
{
    public static IrProgram Lower(MirProgram program)
    {
        var lowered = Lowered(program);
        return new([.. lowered.Select(each => each.Function)], lowered[program.Entry.Index].Function.Symbol);
    }

    /// <summary>The frame of every function of <paramref name="program"/>, in its order, as <see cref="Lower"/> lays it out.</summary>
    public static IReadOnlyList<FrameLayout> Frames(MirProgram program) => [.. Lowered(program).Select(each => each.Frame)];

    private static List<(IrFunction Function, FrameLayout Frame)> Lowered(MirProgram program)
    {
        var layouts = new Layouts(program.Types);
        var symbols = program.Functions.Select(function => FunctionSymbols.Of(function.Name)).ToList();
        return [.. program.Functions.Select((function, index) => Lower(function, symbols[index], new FunctionLowering(function, program.Types, layouts), symbols))];
    }

    /// <summary>
    /// The function, each block's instructions in order, then the instructions its terminator's operands need, then the
    /// terminator; its frame is laid out once every block took the slots it needs.
    /// </summary>
    private static (IrFunction Function, FrameLayout Frame) Lower(MirFunction function, string symbol, FunctionLowering lowering, IReadOnlyList<string> symbols)
    {
        var statements = new StatementLowering(lowering);
        var terminators = new TerminatorLowering(lowering, symbols);
        var blocks = function.Blocks.Select((block, index) =>
        {
            foreach (var statement in block.Statements)
            {
                statement.Accept(statements);
            }

            var terminator = block.Terminator.Accept(terminators);
            return new IrBlock(TerminatorLowering.Label(new MirBlockId(index)), lowering.Take(), terminator);
        }).ToList();
        var frame = lowering.Frame;
        return (new IrFunction(symbol, new IrFrame(frame.Size, frame.Offsets), [.. function.Parameters.Select(FunctionLowering.Slot)], blocks), frame);
    }
}
