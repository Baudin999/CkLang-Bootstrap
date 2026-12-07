namespace CkLang.Compiler.Ir;

/// <summary>
/// An operand of an instruction the lowering into LIR selects over the <see cref="IrWordRegister"/>s: a register, the
/// memory <see cref="Memory.Offset"/> bytes past the address a register holds, or a constant the instruction carries.
/// The three cases are closed.
/// </summary>
public abstract record IrMachineOperand
{
    private IrMachineOperand()
    {
    }

    public sealed record Register(IrWordRegister Name) : IrMachineOperand;

    public sealed record Memory(IrWordRegister Base, int Offset) : IrMachineOperand;

    public sealed record Immediate(long Value) : IrMachineOperand;
}
