using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `movss` or `movsd`: writes the float of <see cref="Format"/> the register <see cref="From"/> holds at the place
/// <see cref="Target"/>, the bytes of its encoding and no more.
/// </summary>
public sealed record IrFloatPut(FloatFormat Format, IrPlace Target, IrFloatRegister From) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatPut(this);
}
