namespace CkLang.Compiler.Ir;

/// <summary>Writes the address of the static object named <see cref="Symbol"/> into the word <see cref="Target"/>.</summary>
public sealed record IrStaticAddress(IrSlot Target, string Symbol) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitStaticAddress(this);
}
