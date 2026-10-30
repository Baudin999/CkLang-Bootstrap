using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// How one function enters and leaves its frame. On entry it saves each register its frame says its slots take,
/// reserves its frame's bytes below them, exactly those and no padding, and writes each parameter from the register the
/// <see cref="CallingConvention"/> passes it in into its slot. A parameter passed on the stack is at its home in the
/// incoming area already, and is read from there into the register it lives in when it lives in one. %rsp is the
/// frame's base from then on. A return gives the frame back and restores the saved registers. A frame of no bytes moves
/// %rsp by none, so no instruction reserves it or gives it back. The function's entry code point is labelled once the
/// frame is entered, and each return's where it begins: a label names an address and takes no byte of the code.
/// </summary>
public sealed class FunctionFrame(EmitTarget target, IrFunction function, FunctionLabels labels)
{
    private readonly IReadOnlyList<string> _saved = [.. function.Frame.Saved.Select(Registers.Quad)];

    public void Enter()
    {
        foreach (var register in _saved)
        {
            target.Writer.Op(Push, register);
        }

        MoveStack(Sub);
        foreach (var (slot, register) in function.InRegisters.Zip(CallingConvention.Of(function.InRegisters.Count)))
        {
            target.Settle(register, slot);
        }

        foreach (var slot in function.Frame.Passed.Keys.OrderBy(slot => slot.Index))
        {
            if (target.Register(slot) is { } register)
            {
                target.Writer.Op(Mov, target.Arrival(slot), register);
            }
        }

        target.Writer.Label(labels.Of(IrFunction.Entry));
    }

    /// <summary>Returns the word of <paramref name="ret"/> to the caller, or no word when it has none.</summary>
    public void Return(IrReturn ret)
    {
        target.Writer.Label(labels.Of(ret.Point));
        if (ret.Value is { } value)
        {
            target.Load(value, CallingConvention.Result);
        }
        MoveStack(X86Names.Add);
        foreach (var register in _saved.Reverse())
        {
            target.Writer.Op(Pop, register);
        }

        target.Writer.Op(Ret);
    }

    /// <summary>Moves %rsp by the frame's bytes with <paramref name="mnemonic"/>, `sub` to reserve them and `add` to give them back.</summary>
    private void MoveStack(string mnemonic)
    {
        if (function.Frame.Bytes != 0)
        {
            target.Writer.Op(mnemonic, AsmWriter.Immediate(function.Frame.Bytes), Rsp);
        }
    }
}
