namespace CkLang.Compiler.Ir;

/// <summary>
/// The word <see cref="Target"/> becomes the index of the first clear bit of the bit string of <see cref="Bytes"/>
/// bytes at <see cref="Bits"/>, bit i being bit i mod 8 of byte i / 8, or 8 times <see cref="Bytes"/> when every bit is
/// set. Only those bytes are read.
/// </summary>
public sealed record IrFirstClear(IrSlot Target, IrLocation Bits, int Bytes) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitFirstClear(this);
}
