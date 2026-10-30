namespace CkLang.Compiler.Ir;

/// <summary>`movsd`: writes the float the register <see cref="From"/> holds into the float slot <see cref="Target"/>.</summary>
public sealed record IrFloatStore(IrSlot Target, IrFloatRegister From) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatStore(this);
}
