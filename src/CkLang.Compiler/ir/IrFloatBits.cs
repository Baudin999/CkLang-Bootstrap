namespace CkLang.Compiler.Ir;

/// <summary>`movq`: writes the 64 bits the float register <see cref="From"/> holds into the word slot <see cref="Target"/>.</summary>
public sealed record IrFloatBits(IrSlot Target, IrFloatRegister From) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatBits(this);
}
