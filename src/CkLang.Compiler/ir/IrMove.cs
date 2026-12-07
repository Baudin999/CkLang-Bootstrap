namespace CkLang.Compiler.Ir;

/// <summary>
/// `mov`: the <see cref="Bits"/> of <see cref="To"/>, a register or memory, take those of <see cref="From"/>. A move
/// into the low bits of a register leaves the others as they were, except that a move of 32 bits clears the 32 above.
/// </summary>
public sealed record IrMove(int Bits, IrMachineOperand From, IrMachineOperand To) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitMove(this);
}
