using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// How one function enters and leaves its frame. On entry it saves each register its allocation uses, reserves its
/// frame's bytes below them, exactly those and no padding, and writes each parameter from the register the
/// <see cref="CallingConvention"/> passes it in into its slot. %rsp is the frame's base from then on. A return gives the
/// frame back and restores the saved registers.
/// </summary>
public sealed class FunctionFrame(EmitTarget target, IrFunction function, IReadOnlyList<string> saved)
{
    /// <summary>
    /// The bytes a call to <paramref name="function"/> takes on the stack while it runs: the return address the call
    /// pushes, each register its entry saves and its frame.
    /// </summary>
    public static int StackBytes(IrFunction function) => StackWord * (1 + Allocation.Of(function).Saved.Count) + function.Frame.Bytes;

    public void Enter()
    {
        foreach (var register in saved)
        {
            target.Writer.Op(Push, register);
        }

        target.Writer.Op(Sub, AsmWriter.Immediate(function.Frame.Bytes), Rsp);
        foreach (var (slot, register) in function.Parameters.Zip(CallingConvention.Of(function.Parameters.Count)))
        {
            target.Settle(register, slot);
        }
    }

    /// <summary>Returns <paramref name="value"/> to the caller, or no word when it is null.</summary>
    public void Return(IrOperand? value)
    {
        if (value is not null)
        {
            target.Load(value, CallingConvention.Result);
        }
        target.Writer.Op(X86Names.Add, AsmWriter.Immediate(function.Frame.Bytes), Rsp);
        foreach (var register in saved.Reverse())
        {
            target.Writer.Op(Pop, register);
        }

        target.Writer.Op(Ret);
    }
}
