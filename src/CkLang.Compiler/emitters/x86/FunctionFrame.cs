using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// How one function enters and leaves its frame, as its <see cref="IrFrame"/> lays it out. On entry it pushes each word
/// register the frame says it saves, moves %rsp by the bytes the frame reserves, and stores each float register it
/// saves in the word the frame gives it, since no instruction pushes a float register. Then it writes each parameter
/// from the register the <see cref="CallingConvention"/> passes it in into its slot, a float from %xmm i. A parameter
/// passed on the stack is at its home in the incoming area already, and is read from there into the register it lives
/// in when it lives in one. A float slot is a word, and every move of a whole float register here, a save, a restore
/// or a parameter's arrival, moves its low 64 bits with `movsd`, which hold an f32 or an f64 whole. %rsp is the frame's
/// base from then on. A return reads the float registers back, gives the frame and their words back and pops the word
/// registers. Nothing reserved moves %rsp by none, so no instruction reserves it or gives it back. The function's
/// entry code point is labelled once the frame is entered, and each return's once the word it returns is in %rax, while
/// the frame still holds every slot, since %rax holds none: a label names an address and takes no byte of the code.
/// </summary>
public sealed class FunctionFrame(EmitTarget target, IrFunction function, FunctionLabels labels)
{
    private readonly IrFrame _frame = function.Frame;

    public void Enter()
    {
        foreach (var register in _frame.Pushed)
        {
            target.Writer.Op(Push, Registers.Quad(register));
        }

        MoveStack(Sub);
        foreach (var (register, index) in _frame.StoredFloats.Select((register, index) => (register, index)))
        {
            target.Writer.Op(Movsd, Registers.Quad(register), Stored(index));
        }

        foreach (var (slot, register) in function.InRegisters.Zip(CallingConvention.Of(function.InRegisters.Count)))
        {
            target.Settle(register, slot);
        }

        foreach (var (slot, register) in function.InFloatRegisters.Zip(IrRegisters.FloatArguments))
        {
            target.Writer.Op(Movsd, Registers.Float(register), target.Slot(slot));
        }

        foreach (var slot in _frame.Passed.Keys.OrderBy(slot => slot.Index))
        {
            if (_frame.Registers.TryGetValue(slot, out var register))
            {
                target.Writer.Op(IrRegisters.Float(register) ? Movsd : Mov, target.Arrival(slot), Registers.Quad(register));
            }
        }

        target.Writer.Label(labels.Of(IrFunction.Entry));
    }

    /// <summary>Returns the word of <paramref name="ret"/> to the caller, or no word when it has none.</summary>
    public void Return(IrReturn ret)
    {
        if (ret.Value is { } value)
        {
            target.Load(value, CallingConvention.Result);
        }

        target.Writer.Label(labels.Of(ret.Point));

        foreach (var (register, index) in _frame.StoredFloats.Select((register, index) => (register, index)))
        {
            target.Writer.Op(Movsd, Stored(index), Registers.Quad(register));
        }

        MoveStack(X86Names.Add);
        foreach (var register in _frame.Pushed.Reverse())
        {
            target.Writer.Op(Pop, Registers.Quad(register));
        }

        target.Writer.Op(Ret);
    }

    /// <summary>The memory operand of the word the frame stores its <paramref name="index"/>-th saved float register in.</summary>
    private string Stored(int index) => AsmWriter.Memory(_frame.Stored(index), Rsp);

    /// <summary>Moves %rsp by the bytes the frame reserves with <paramref name="mnemonic"/>, `sub` to reserve them and `add` to give them back.</summary>
    private void MoveStack(string mnemonic)
    {
        if (_frame.Reserved != 0)
        {
            target.Writer.Op(mnemonic, AsmWriter.Immediate(_frame.Reserved), Rsp);
        }
    }
}
