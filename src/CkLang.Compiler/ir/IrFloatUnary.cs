using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `into = op(into)`: one SSE operation at <see cref="Format"/> over the float the register <see cref="Into"/> holds,
/// whose answer replaces it there.
/// </summary>
public sealed record IrFloatUnary(IrFloatUnaryOperation Operation, FloatFormat Format, IrFloatRegister Into) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatUnary(this);
}
