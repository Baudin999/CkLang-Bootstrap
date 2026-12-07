using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Goes on at the code point <see cref="Target"/> of the same block when the comparison <see cref="Holds"/> holds of the
/// register and the operand the <see cref="IrArithmeticOperation.Compare"/> before it compared, the register on the
/// left; else at the next instruction.
/// </summary>
public sealed record IrJumpWhen(FloorOperation Holds, IrLabel Target) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitJumpWhen(this);
}
