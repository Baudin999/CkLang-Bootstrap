using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.ToLir.MachineCode;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Instruction selection once every slot has its register or its home: the code the machine runs for a function, and
/// for the stub of each raise that nothing traps. A function's code enters its frame, then runs each block in order
/// from its code point, each ending by falling through to the next one when it goes on there. Every choice of an
/// instruction, a register or a code point is made here, so the emitter prints each line as it is.
/// </summary>
public static class MachineSelection
{
    /// <summary>
    /// The code of a function whose slots live as <paramref name="frame"/> says, whose word parameters arrive in the
    /// slots <paramref name="inRegisters"/> and whose float ones in <paramref name="inFloatRegisters"/>, and whose
    /// blocks are <paramref name="blocks"/>, the first being the entry.
    /// </summary>
    public static IReadOnlyList<IrMachine> Of(IrFrame frame, IReadOnlyList<IrSlot> inRegisters, IReadOnlyList<IrSlot> inFloatRegisters,
        IReadOnlyList<IrBlock> blocks)
    {
        var code = new MachineCode();
        var operands = new SlotOperands(code, frame);
        var instructions = new InstructionSelection(code, operands);
        var entry = new FrameSelection(code, operands, frame);
        entry.Enter(inRegisters, inFloatRegisters);
        for (var index = 0; index < blocks.Count; index++)
        {
            var block = blocks[index];
            code.Point(block.Label);
            foreach (var instruction in block.Instructions)
            {
                instruction.Accept(instructions);
            }

            IrLabel? next = null;
            if (index + 1 < blocks.Count)
            {
                next = blocks[index + 1].Label;
            }

            block.Terminator.Accept(new TerminatorSelection(code, operands, entry, next));
        }

        return code.Lines;
    }

    /// <summary>
    /// The stub of each raise: it ends the process with <paramref name="status"/> through the crt's `ck_syscall`, the
    /// one place a syscall is made, which reads exit_group's number from %edi and the status from %esi, once it aligns
    /// the stack for that call. exit_group never returns, and `hlt` faults should it.
    /// </summary>
    public static IReadOnlyList<IrRaiseStub> Raises(int status)
    {
        var stubs = new List<IrRaiseStub>();
        foreach (var kind in Enum.GetValues<RaiseKind>())
        {
            var code = new MachineCode();
            code.Op(IrOpcode.And, Immediate(-IrTarget.StackAlignment), Quad(IrRegister.Rsp));
            code.Op(IrOpcode.Mov, Immediate(IrTarget.ExitGroupCall), Named(IrRegister.Rdi, IrTarget.LongBits));
            code.Op(IrOpcode.Mov, Immediate(status), Named(IrRegister.Rsi, IrTarget.LongBits));
            code.Call(IrTarget.SyscallSymbol);
            code.Op(IrOpcode.Hlt);
            stubs.Add(new IrRaiseStub(kind, code.Lines));
        }

        return stubs;
    }
}
