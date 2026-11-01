namespace CkLang.Compiler.Ir;

/// <summary>
/// Bit <see cref="Bit"/>, a word, of the bit string at <see cref="Bits"/> set when <see cref="Filled"/> and cleared
/// else; bit i is bit i mod 8 of byte i / 8. Only the byte that holds it is read and written.
/// </summary>
public sealed record IrMark(IrLocation Bits, IrOperand Bit, bool Filled) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitMark(this);
}
