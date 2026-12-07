using CkLang.Compiler.Ir;
using static CkLang.Compiler.ToLir.MachineCode;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Selects how one function enters and leaves its frame, as its <see cref="IrFrame"/> lays it out. On entry it pushes
/// each word register the frame says it saves, moves %rsp by the bytes the frame reserves, and stores each float
/// register it saves in the word the frame gives it, since no instruction pushes a float register. Then it writes each
/// parameter from the register the calling convention passes it in into its slot: word i from
/// <see cref="IrRegisters.WordArguments"/>, float i from <see cref="IrRegisters.FloatArguments"/>. A parameter passed on
/// the stack is at its home in the incoming area already, and is read from there into the register it lives in when it
/// lives in one. A float slot is a word, and every move of a whole float register here, a save, a restore or a
/// parameter's arrival, moves its low 64 bits with `movsd`, which hold an f32 or an f64 whole. %rsp is the frame's base
/// from then on. A return reads the float registers back, gives the frame and their words back and pops the word
/// registers. Nothing reserved moves %rsp by none, so no instruction reserves it or gives it back. The function's entry
/// code point follows once the frame is entered, and each return's once the word it returns is in
/// <see cref="IrRegisters.WordResult"/>, while the frame still holds every slot, since that register holds none.
/// </summary>
public sealed class FrameSelection(MachineCode code, SlotOperands operands, IrFrame frame)
{
    private readonly List<IrLabel> _returns = [];

    /// <summary>The code point each return selected so far begins at, in order.</summary>
    public IReadOnlyList<IrLabel> Returns => _returns;

    public void Enter(IReadOnlyList<IrSlot> inRegisters, IReadOnlyList<IrSlot> inFloatRegisters)
    {
        foreach (var register in frame.Pushed)
        {
            code.Op(IrOpcode.Push, Quad(register));
        }

        MoveStack(IrOpcode.Sub);
        foreach (var (register, index) in frame.StoredFloats.Select((register, index) => (register, index)))
        {
            code.Op(IrOpcode.Movsd, Quad(register), Stored(index));
        }

        foreach (var (slot, register) in inRegisters.Zip(Arguments(inRegisters.Count)))
        {
            operands.Settle(register, slot);
        }

        foreach (var (slot, register) in inFloatRegisters.Zip(IrRegisters.FloatArguments))
        {
            code.Op(IrOpcode.Movsd, Quad(register), operands.Slot(slot));
        }

        foreach (var slot in frame.Passed.Keys.OrderBy(slot => slot.Index))
        {
            Arrive(slot);
        }

        code.Point(IrFunction.Entry);
    }

    /// <summary>A parameter passed on the stack that lives in a register, read from its home in the incoming area into it.</summary>
    private void Arrive(IrSlot slot)
    {
        if (!frame.Registers.TryGetValue(slot, out var register))
        {
            return;
        }

        var move = IrOpcode.Mov;
        if (IrRegisters.Float(register))
        {
            move = IrOpcode.Movsd;
        }

        code.Op(move, operands.Arrival(slot), Quad(register));
    }

    /// <summary>Returns the word of <paramref name="ret"/> to the caller, or no word when it has none.</summary>
    public void Return(IrReturn ret)
    {
        if (ret.Value is { } value)
        {
            operands.Load(value, IrRegisters.WordResult);
        }

        code.Point(ret.Point);
        _returns.Add(ret.Point);
        foreach (var (register, index) in frame.StoredFloats.Select((register, index) => (register, index)))
        {
            code.Op(IrOpcode.Movsd, Stored(index), Quad(register));
        }

        MoveStack(IrOpcode.Add);
        foreach (var register in frame.Pushed.Reverse())
        {
            code.Op(IrOpcode.Pop, Quad(register));
        }

        code.Op(IrOpcode.Ret);
    }

    /// <summary>The registers <paramref name="count"/> words a call passes in registers travel in, by their place among them.</summary>
    public static IReadOnlyList<IrRegister> Arguments(int count)
    {
        if (count > IrRegisters.WordArguments.Count)
        {
            throw new InvalidOperationException($"compiler bug: the LIR passes {count} words in registers, past the target's {IrRegisters.WordArguments.Count}");
        }

        return [.. IrRegisters.WordArguments.Take(count)];
    }

    /// <summary>The memory of the word the frame stores its <paramref name="index"/>-th saved float register in.</summary>
    private IrMachineOperand Stored(int index) => At(frame.Stored(index), IrRegister.Rsp);

    /// <summary>Moves %rsp by the bytes the frame reserves with <paramref name="opcode"/>, `sub` to reserve them and `add` to give them back.</summary>
    private void MoveStack(IrOpcode opcode)
    {
        if (frame.Reserved != 0)
        {
            code.Op(opcode, Immediate(frame.Reserved), Quad(IrRegister.Rsp));
        }
    }
}
