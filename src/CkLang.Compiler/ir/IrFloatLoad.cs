using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `movss` or `movsd`: writes the float of <see cref="Format"/> that <see cref="From"/> gives into the float register
/// <see cref="Into"/>: the float a float slot holds, a constant's IEEE 754 bits, or the float stored at a place.
/// </summary>
public sealed record IrFloatLoad(FloatFormat Format, IrFloatRegister Into, IrOperand From) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatLoad(this);
}
