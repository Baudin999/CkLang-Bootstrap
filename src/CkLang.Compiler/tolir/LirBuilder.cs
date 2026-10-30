using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Lowers a MIR program to LIR, one function at a time and each block to the block of its number. Every function takes
/// the symbol of its name, and every local of a function becomes the slot of its number. A slot lives in a register or
/// in the function's frame, which the lowering lays out by the layout layer's answers for the program's types. Once every frame is laid out, it counts
/// the stack the program needs, which the program reserves as its own.
/// </summary>
public static class LirBuilder
{
    /// <summary>The LIR of <paramref name="program"/>, each node it lowers marked in <paramref name="sink"/> as the one worked on.</summary>
    public static IrProgram Lower(MirProgram program, ErrorSink sink) => Lowered(program, sink).Program;

    /// <summary>The LIR of <paramref name="program"/>, as <see cref="Lower"/> lowers it, with the frame it lays out for each function, in order.</summary>
    public static (IrProgram Program, IReadOnlyList<FrameLayout> Frames) Lowered(MirProgram program, ErrorSink sink)
    {
        var layouts = new Layouts(program.Types);
        var symbols = program.Functions.Select(function => FunctionSymbols.Of(function.Name)).ToList();
        IReadOnlyList<(IrFunction Function, FrameLayout Frame)> lowered = [.. program.Functions.Select((function, index) =>
            sink.Within(function.Source, () => Lower(function, symbols[index], new FunctionLowering(function, program.Types, layouts, sink), symbols, sink)))];
        IReadOnlyList<IrFunction> functions = [.. lowered.Select(each => each.Function)];
        var stack = StackAccount.Of(program, functions, sink);
        return (new IrProgram(functions, symbols[program.Entry.Index], stack), [.. lowered.Select(each => each.Frame)]);
    }

    /// <summary>
    /// The function, each block's instructions in order, then the instructions its terminator's operands need, then the
    /// terminator. Its slots take their registers once every block names them, and its frame is laid out then, of the
    /// slots that live in memory.
    /// </summary>
    private static (IrFunction Function, FrameLayout Frame) Lower(MirFunction function, string symbol, FunctionLowering lowering, IReadOnlyList<string> symbols,
        ErrorSink sink)
    {
        var statements = new StatementLowering(lowering);
        var terminators = new TerminatorLowering(lowering, symbols);
        var blocks = function.Blocks.Select((block, index) =>
        {
            foreach (var statement in block.Statements)
            {
                sink.Within(statement.Source, () => statement.Accept(statements));
            }

            var terminator = sink.Within(block.Terminator.Source, () => block.Terminator.Accept(terminators)) with { Source = block.Terminator.Source };
            return new IrBlock(TerminatorLowering.Label(new MirBlockId(index)), lowering.Take(), terminator, block.Source);
        }).ToList();
        IReadOnlyList<IrSlot> parameters = [.. function.Parameters.Select(FunctionLowering.Slot)];
        var registers = RegisterAllocation.Of(parameters, blocks);
        var frame = lowering.Frame(registers);
        return (new IrFunction(symbol, new IrFrame(frame.Size, frame.Offsets, lowering.Passed, registers),
            CallWords.InRegisters(parameters), blocks, function.Source), frame);
    }
}
