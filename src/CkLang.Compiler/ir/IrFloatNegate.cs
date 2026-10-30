namespace CkLang.Compiler.Ir;

/// <summary>
/// `xorpd`: flips the sign bit of the float the register <see cref="Into"/> holds by the register <see cref="Sign"/>,
/// which holds the sign bit alone. That is IEEE 754's negation: every other bit is kept, so the negation of a NaN is
/// the NaN of the other sign, and of 0 the 0 of the other sign.
/// </summary>
public sealed record IrFloatNegate(IrFloatRegister Into, IrFloatRegister Sign) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatNegate(this);
}
