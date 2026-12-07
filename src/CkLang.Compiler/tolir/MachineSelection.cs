using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Instruction selection once every slot has its register or its home: the code the machine runs for a function, and
/// for the stub of each raise that nothing traps. A function's code enters its frame, then runs each block in order
/// from its code point, each ending by falling through to the next one when it goes on there. Every choice of an
/// instruction, a register, a code point or a piece of read-only data is made here, so the emitter prints each line as
/// it is. The blocks are the selection's input and stay in tolir: the function holds the code they select.
/// </summary>
public static class MachineSelection
{
    /// <summary>
    /// The function of <paramref name="symbol"/>, whose slots live as <paramref name="frame"/> says, whose word
    /// parameters arrive in the slots <paramref name="inRegisters"/> and whose float ones in
    /// <paramref name="inFloatRegisters"/>, as the code selected from <paramref name="blocks"/>, the first being the
    /// entry; and the read-only data that code reads.
    /// </summary>
    public static (IrFunction Function, IReadOnlyList<IrStatic> Data) Of(string symbol, string name, string label, IrFrame frame, IReadOnlyList<IrSlot> inRegisters,
        IReadOnlyList<IrSlot> inFloatRegisters, IReadOnlyList<IrBlock> blocks, SourceId source)
    {
        var code = new MachineCode(source);
        var data = new ReadOnlyData(symbol);
        var operands = new SlotOperands(code, data, frame);
        var instructions = new InstructionSelection(code, operands);
        var entry = new FrameSelection(code, operands, frame);
        entry.Enter(inRegisters, inFloatRegisters);
        for (var index = 0; index < blocks.Count; index++)
        {
            var block = blocks[index];
            code.From(block.Source);
            code.Point(block.Label);
            foreach (var instruction in block.Instructions)
            {
                code.From(instruction.Source);
                instruction.Accept(instructions);
            }

            IrLabel? next = null;
            if (index + 1 < blocks.Count)
            {
                next = blocks[index + 1].Label;
            }

            code.From(block.Terminator.Source);
            block.Terminator.Accept(new TerminatorSelection(code, operands, data, entry, next));
        }

        return (new IrFunction(symbol, name, label, frame, code.Lines, entry.Returns, source), data.Objects);
    }

    /// <summary>
    /// The stub of each raise: it ends the process with <paramref name="status"/> through exit_group, made on an aligned
    /// stack. exit_group never returns, and `hlt` faults should it. No source writes a stub: every program has them.
    /// </summary>
    public static IReadOnlyList<IrRaiseStub> Raises(int status)
    {
        var stubs = new List<IrRaiseStub>();
        foreach (var kind in Enum.GetValues<RaiseKind>())
        {
            var code = new MachineCode(default);
            AlignedSyscall.Select(code, IrTarget.ExitGroupCall, status, []);
            code.Op(IrOpcode.Hlt);
            stubs.Add(new IrRaiseStub(kind, code.Lines));
        }

        return stubs;
    }
}
