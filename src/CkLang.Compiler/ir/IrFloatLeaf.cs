namespace CkLang.Compiler.Ir;

/// <summary>
/// `into = into op right`: one SSE2 operation over the float the register <see cref="Into"/> holds, its left operand,
/// and the float <see cref="Right"/>, the float a float slot holds, a constant's IEEE 754 bits, or the float stored at
/// a place. Its answer replaces the left operand in <see cref="Into"/>.
/// </summary>
public sealed record IrFloatLeaf(IrFloatOperation Operation, IrFloatRegister Into, IrOperand Right) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatLeaf(this);
}
