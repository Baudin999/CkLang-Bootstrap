using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Lowers a MIR program to LIR, one function at a time and each block to the block of its number. Every function takes
/// the symbol of its name, and every local of a function becomes the slot of its number. A slot lives in a register or
/// in the function's frame, which the lowering lays out by the layout layer's answers for the program's types. Each
/// root takes the entry the crt calls, <see cref="RootEntry"/>, and once every frame is laid out, the stack its run
/// needs, which the run reserves as its own. Once a function's slots have their registers and its frame is laid out,
/// <see cref="JumpThreading"/> threads its jumps and <see cref="MachineSelection"/> selects its code. Every raise that
/// nothing traps goes on at the stub of its kind, which ends the run with <see cref="ExitStatus.UntrappedRaise"/>.
/// </summary>
public static class LirBuilder
{
    /// <summary>
    /// The LIR of <paramref name="program"/>, function i of it lowered from function i of the MIR, each node it lowers
    /// marked in <paramref name="sink"/> as the one worked on.
    /// </summary>
    public static IrProgram Lower(MirProgram program, ErrorSink sink)
    {
        var layouts = new Layouts(program.Types, IrTarget.Reach, sink);
        var symbols = program.Functions.Select(function => FunctionSymbols.Of(function.Name)).ToList();
        IReadOnlyList<(IrFunction Function, IReadOnlyList<IrStatic> Data)> lowered = [.. program.Functions.Select((function, index) =>
            sink.Within(function.Source, () => Lower(function, symbols[index], new FunctionLowering(function, program.Types, layouts, sink), symbols, sink)))];
        IReadOnlyList<IrFunction> functions = [.. lowered.Select(each => each.Function)];
        IReadOnlyList<(IrFunction Function, IReadOnlyList<IrStatic> Data)> entries =
            [.. program.Roots.Select(root => RootEntry.Of(program.Functions[root.Index], symbols[root.Index]))];
        var stacks = StackAccount.Of(program, functions, [.. entries.Select(entry => entry.Function)], sink);
        IReadOnlyList<IrRoot> roots = [.. program.Roots.Select((root, index) => new IrRoot(symbols[root.Index], entries[index].Function, stacks[index]))];
        IReadOnlyList<IrStatic> data = [.. lowered.SelectMany(each => each.Data), .. entries.SelectMany(entry => entry.Data)];
        IReadOnlyList<IrStatic> statics = [.. StaticLowering.Of(program.Statics, layouts), .. data.DistinctBy(each => each.Symbol)];
        var raises = MachineSelection.Raises(ExitStatus.UntrappedRaise);
        return new IrProgram(functions, roots, statics, raises);
    }

    /// <summary>
    /// The function, each block's instructions in order, then the instructions its terminator's operands need, then the
    /// terminator. Its slots take their registers once every block names them, and its frame is laid out then, of the
    /// slots that live in memory, each named one a home of the frame.
    /// </summary>
    private static (IrFunction Function, IReadOnlyList<IrStatic> Data) Lower(MirFunction function, string symbol, FunctionLowering lowering, IReadOnlyList<string> symbols,
        ErrorSink sink)
    {
        var floats = new FloatSelection(lowering);
        var statements = new StatementLowering(lowering, floats);
        var blocks = function.Blocks.Select((block, index) =>
        {
            foreach (var statement in block.Statements)
            {
                sink.Within(statement.Source, () => statement.Accept(statements));
            }

            var terminators = new TerminatorLowering(lowering, floats, symbols, new MirBlockId(index));
            var terminator = sink.Within(block.Terminator.Source, () => block.Terminator.Accept(terminators)) with { Source = block.Terminator.Source };
            return new IrBlock(TerminatorLowering.Label(new MirBlockId(index)), lowering.Take(), terminator, block.Source);
        }).ToList();
        IReadOnlyList<IrSlot> parameters = [.. function.Parameters.Select(FunctionLowering.Slot)];
        var registers = RegisterAllocation.Of(parameters, blocks, slot => lowering.Float(slot) is not null);
        var frame = lowering.Frame(registers);
        var passing = lowering.Parameters;
        return Function(symbol, function.Name.Label, frame, passing.InRegisters, passing.InFloatRegisters, blocks, function.Source);
    }

    /// <summary>
    /// The function of <paramref name="symbol"/>, its <paramref name="blocks"/> threaded and its code selected from
    /// them, once its slots live as <paramref name="frame"/> says; and the read-only data its code reads.
    /// </summary>
    public static (IrFunction Function, IReadOnlyList<IrStatic> Data) Function(string symbol, string label, IrFrame frame, IReadOnlyList<IrSlot> inRegisters,
        IReadOnlyList<IrSlot> inFloatRegisters, IReadOnlyList<IrBlock> blocks, SourceId source)
    {
        var threaded = JumpThreading.Of(blocks);
        return MachineSelection.Of(symbol, label, frame, inRegisters, inFloatRegisters, threaded, source);
    }
}
