namespace CkLang.Compiler.Ir;

/// <summary>
/// The word <see cref="Target"/> becomes 1 when bit <see cref="Bit"/>, a word, of the bit string at <see cref="Bits"/>
/// is set and 0 else; bit i is bit i mod 8 of byte i / 8. Only the byte that holds it is read.
/// </summary>
public sealed record IrTestBit(IrSlot Target, IrLocation Bits, IrOperand Bit) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitTestBit(this);
}
