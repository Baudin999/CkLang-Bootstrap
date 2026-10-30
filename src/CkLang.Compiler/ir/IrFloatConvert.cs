using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `cvtsi2ssq` or `cvtsi2sdq`: writes the float of <see cref="Format"/> nearest the word the slot <see cref="Word"/>
/// holds, read signed, into the register <see cref="Into"/>. A word holds every value of its integer type extended to
/// 64 bits, so the word is the integer.
/// </summary>
public sealed record IrFloatConvert(FloatFormat Format, IrFloatRegister Into, IrSlot Word) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatConvert(this);
}
