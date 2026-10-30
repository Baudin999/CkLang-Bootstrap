using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `movss` or `movsd`: writes the float of <see cref="Format"/> the register <see cref="From"/> holds
/// <see cref="Offset"/> bytes from the base of the caller's frame, into its outgoing area, where the callee reads the
/// float parameter it passes on the stack at the same offset of its incoming area.
/// </summary>
public sealed record IrFloatPass(FloatFormat Format, int Offset, IrFloatRegister From) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatPass(this);
}
