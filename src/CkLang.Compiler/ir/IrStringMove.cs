namespace CkLang.Compiler.Ir;

/// <summary>
/// `movs`: the <see cref="Bits"/> at the address %rdi holds take those at the address %rsi holds, and both step past
/// them, the direction flag being clear, as the System V ABI keeps it. When <see cref="Repeated"/>, `rep` moves %rcx of
/// them, one after another, and leaves %rcx 0.
/// </summary>
public sealed record IrStringMove(int Bits, bool Repeated) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitStringMove(this);
}
