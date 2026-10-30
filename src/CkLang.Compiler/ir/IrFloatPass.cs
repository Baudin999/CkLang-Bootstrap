namespace CkLang.Compiler.Ir;

/// <summary>
/// `movsd`: writes the float the register <see cref="From"/> holds <see cref="Offset"/> bytes from the base of the
/// caller's frame, into its outgoing area, where the callee reads the float parameter it passes on the stack at the
/// same offset of its incoming area.
/// </summary>
public sealed record IrFloatPass(int Offset, IrFloatRegister From) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatPass(this);
}
