using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `xorps` or `xorpd`: flips the sign bit of the float of <see cref="Format"/> the register <see cref="Into"/> holds
/// by the register <see cref="Sign"/>, which holds that format's sign bit alone. That is IEEE 754's negation: every
/// other bit is kept, so the negation of a NaN is the NaN of the other sign, and of 0 the 0 of the other sign.
/// </summary>
public sealed record IrFloatNegate(FloatFormat Format, IrFloatRegister Into, IrFloatRegister Sign) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatNegate(this);
}
