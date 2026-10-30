using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `into = into op right`: one SSE operation at <see cref="Format"/> over the float the register <see cref="Into"/>
/// holds, its left operand, and the float <see cref="Right"/>, the float a float slot holds, a constant's IEEE 754
/// bits, or the float stored at a place. Its answer replaces the left operand in <see cref="Into"/>.
/// </summary>
public sealed record IrFloatLeaf(IrFloatOperation Operation, FloatFormat Format, IrFloatRegister Into, IrOperand Right) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatLeaf(this);
}
