using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `into = into op right`: one arithmetic SSE operation at <see cref="Format"/> over the floats two registers hold, the
/// left operand in <see cref="Into"/>, which its answer replaces, and the right one in <see cref="Right"/>, which may be
/// <see cref="Into"/> itself.
/// </summary>
public sealed record IrFloatCombine(IrFloatOperation Operation, FloatFormat Format, IrFloatRegister Into, IrFloatRegister Right) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatCombine(this);
}
