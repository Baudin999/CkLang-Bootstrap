namespace CkLang.Compiler.Ir;

/// <summary>The word slot <see cref="Target"/> takes the word the register <see cref="From"/> holds.</summary>
public sealed record IrWordStore(IrSlot Target, IrWordRegister From) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitWordStore(this);
}
