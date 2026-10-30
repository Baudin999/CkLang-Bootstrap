namespace CkLang.Compiler.Ir;

/// <summary>
/// `movsd`: writes the float <see cref="From"/> into the float register <see cref="Into"/>: the float a float slot
/// holds, a constant's IEEE 754 bits, or the float stored at a place.
/// </summary>
public sealed record IrFloatLoad(IrFloatRegister Into, IrOperand From) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatLoad(this);
}
