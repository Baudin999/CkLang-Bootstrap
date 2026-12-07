namespace CkLang.Compiler.Ir;

/// <summary>`lea`: the register <see cref="Into"/> takes the address of <see cref="Of"/>.</summary>
public sealed record IrRegisterAddress(IrWordRegister Into, IrLocation Of) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitRegisterAddress(this);
}
