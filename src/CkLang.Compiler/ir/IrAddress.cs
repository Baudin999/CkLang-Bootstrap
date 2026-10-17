namespace CkLang.Compiler.Ir;

/// <summary>Writes the address the value at <see cref="Of"/> starts at into the word <see cref="Target"/>.</summary>
public sealed record IrAddress(IrSlot Target, IrLocation Of) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitAddress(this);
}
