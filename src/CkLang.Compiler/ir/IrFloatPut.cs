namespace CkLang.Compiler.Ir;

/// <summary>`movsd`: writes the float the register <see cref="From"/> holds at the place <see cref="Target"/>, all its bits.</summary>
public sealed record IrFloatPut(IrPlace Target, IrFloatRegister From) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFloatPut(this);
}
