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
/// needs, which the run reserves as its own. Once the stack is counted, <see cref="JumpThreading"/> threads every
/// function's jumps. Every raise that nothing traps goes on at the stub of its kind, which ends the run with
/// <see cref="ExitStatus.UntrappedRaise"/>.
/// </summary>
public static class LirBuilder
{
    /// <summary>The LIR of <paramref name="program"/>, each node it lowers marked in <paramref name="sink"/> as the one worked on.</summary>
    public static IrProgram Lower(MirProgram program, ErrorSink sink) => Lowered(program, sink).Program;

    /// <summary>The LIR of <paramref name="program"/>, as <see cref="Lower"/> lowers it, with the frame it lays out for each function, in order.</summary>
    public static (IrProgram Program, IReadOnlyList<FrameLayout> Frames) Lowered(MirProgram program, ErrorSink sink)
    {
        var layouts = new Layouts(program.Types, IrTarget.Reach, sink);
        var symbols = program.Functions.Select(function => FunctionSymbols.Of(function.Name)).ToList();
        IReadOnlyList<(IrFunction Function, FrameLayout Frame)> lowered = [.. program.Functions.Select((function, index) =>
            sink.Within(function.Source, () => Lower(function, symbols[index], new FunctionLowering(function, program.Types, layouts, sink), symbols, sink)))];
        IReadOnlyList<IrFunction> functions = [.. lowered.Select(each => each.Function)];
        IReadOnlyList<IrFunction> entries = [.. program.Roots.Select(root => RootEntry.Of(program.Functions[root.Index], symbols[root.Index]))];
        var stacks = StackAccount.Of(program, functions, entries, sink);
        IReadOnlyList<IrRoot> roots = [.. program.Roots.Select((root, index) => new IrRoot(symbols[root.Index], JumpThreading.Of(entries[index]), stacks[index]))];
        var statics = StaticLowering.Of(program.Statics, layouts);
        IReadOnlyList<IrRaiseStub> raises = [.. Enum.GetValues<RaiseKind>().Select(kind => new IrRaiseStub(kind, ExitStatus.UntrappedRaise))];
        return (new IrProgram([.. functions.Select(JumpThreading.Of)], roots, statics, raises), [.. lowered.Select(each => each.Frame)]);
    }

    /// <summary>
    /// The function, each block's instructions in order, then the instructions its terminator's operands need, then the
    /// terminator. Its slots take their registers once every block names them, and its frame is laid out then, of the
    /// slots that live in memory, each named one a home of the frame.
    /// </summary>
    private static (IrFunction Function, FrameLayout Frame) Lower(MirFunction function, string symbol, FunctionLowering lowering, IReadOnlyList<string> symbols,
        ErrorSink sink)
    {
        var floats = new FloatSelection(lowering);
        var statements = new StatementLowering(lowering, floats, new MoveSelection(lowering));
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
        return (new IrFunction(symbol, function.Name.Label, new IrFrame(frame.Size, frame.Offsets, lowering.Passed, registers, Homes(function, frame, registers)),
            lowering.Parameters.InRegisters, lowering.Parameters.InFloatRegisters, blocks, function.Source), frame);
    }

    /// <summary>
    /// Each local of <paramref name="function"/> the source names that lives in memory, in the frame or at its home in
    /// the incoming area, and not in one of <paramref name="registers"/>, with the bytes <paramref name="frame"/> gives it.
    /// </summary>
    private static IReadOnlyList<IrHome> Homes(MirFunction function, FrameLayout frame, IReadOnlyDictionary<IrSlot, IrRegister> registers) =>
    [
        .. function.Locals.Select((local, index) => (local, Slot: new IrSlot(index)))
            .Where(each => each.local.Name is not null && !registers.ContainsKey(each.Slot))
            .Select(each => new IrHome(each.Slot, each.local.Source, each.local.Written, frame.Extents[each.Slot.Index])),
    ];
}
