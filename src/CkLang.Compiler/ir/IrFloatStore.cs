using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>`movss` or `movsd`: writes the float of <see cref="Format"/> the register <see cref="From"/> holds into the float slot <see cref="Target"/>.</summary>
public sealed record IrFloatStore(FloatFormat Format, IrSlot Target, IrFloatRegister From) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatStore(this);
}
