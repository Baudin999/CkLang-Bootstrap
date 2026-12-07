using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Raises <see cref="Kind"/> unless the float of <see cref="Format"/> the register <see cref="Value"/> holds lies from
/// <see cref="Least"/> up to below <see cref="Below"/>, two constants of the format by their IEEE 754 bits: a NaN lies
/// nowhere, so it fails. It changes nothing. A float that fails goes on at <see cref="Answers"/> instead of the raise
/// when that names a block.
/// </summary>
public sealed record IrFloatCheckRange(FloatFormat Format, IrFloatRegister Value, IrOperand.Constant Least, IrOperand.Constant Below, RaiseKind Kind)
    : IrInstruction
{
    /// <summary>The block a float that fails goes on at instead of the raise, or null when it raises.</summary>
    public IrLabel? Answers { get; init; }

    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatCheckRange(this);
}
