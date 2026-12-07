namespace CkLang.Compiler.Ir;

/// <summary>
/// One operation of the machine over the <see cref="Bits"/> of the register <see cref="Into"/> and of
/// <see cref="From"/>, as <see cref="IrArithmeticOperation"/> says what it writes into <see cref="Into"/>.
/// </summary>
public sealed record IrArithmetic(IrArithmeticOperation Operation, int Bits, IrMachineOperand From, IrWordRegister Into) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitArithmetic(this);
}
