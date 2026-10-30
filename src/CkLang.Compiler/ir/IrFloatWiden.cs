namespace CkLang.Compiler.Ir;

/// <summary>
/// `cvtss2sd`: writes the binary64 equal to the binary32 <see cref="From"/> gives, the float a float slot holds, a
/// constant's IEEE 754 bits, or the float stored at a place, into the register <see cref="Into"/>. Every binary32 is a
/// binary64 exactly, and a quiet NaN stays one of its sign and its payload, so nothing rounds.
/// </summary>
public sealed record IrFloatWiden(IrFloatRegister Into, IrOperand From) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatWiden(this);
}
