namespace CkLang.Compiler.Ir;

/// <summary>
/// An operand of an instruction of the machine: a register at a width, memory at an address, an immediate, or memory
/// addressed from %rip: a static object, a log of the function, or a float constant kept beside the code, which an SSE
/// instruction reads since it takes no immediate. The cases are closed.
/// </summary>
public abstract record IrMachineOperand
{
    private IrMachineOperand()
    {
    }

    /// <summary>The low <see cref="Bits"/> of the word register <see cref="Name"/>, or the float register <see cref="Name"/> whole.</summary>
    public sealed record Register(IrRegister Name, int Bits) : IrMachineOperand;

    /// <summary>
    /// The memory <see cref="Offset"/> bytes from the address <see cref="Base"/> holds, plus <see cref="Scale"/> times
    /// the word <see cref="Index"/> holds when it has one.
    /// </summary>
    public sealed record Memory(int Offset, IrRegister Base, IrRegister? Index, int Scale) : IrMachineOperand;

    public sealed record Immediate(long Value) : IrMachineOperand;

    /// <summary>The static object of <see cref="Symbol"/>.</summary>
    public sealed record Static(string Symbol) : IrMachineOperand;

    /// <summary>The bytes of the function's log at <see cref="Label"/>.</summary>
    public sealed record Log(IrLabel Label) : IrMachineOperand;

    /// <summary>The float constant whose IEEE 754 encoding is <see cref="Bits"/>.</summary>
    public sealed record FloatConstant(long Bits) : IrMachineOperand;
}
