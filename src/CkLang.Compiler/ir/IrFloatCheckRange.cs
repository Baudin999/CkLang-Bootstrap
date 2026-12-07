using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Goes on at <see cref="Fails"/>, a raise's stub or the block that answers the failure, unless the float of
/// <see cref="Format"/> the register <see cref="Value"/> holds lies from <see cref="Least"/> up to below
/// <see cref="Below"/>, two constants of the format by their IEEE 754 bits: a NaN lies nowhere, so it fails. It changes
/// nothing.
/// </summary>
public sealed record IrFloatCheckRange(FloatFormat Format, IrFloatRegister Value, IrOperand.Constant Least, IrOperand.Constant Below, IrDestination Fails)
    : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatCheckRange(this);
}
