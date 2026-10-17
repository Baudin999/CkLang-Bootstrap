namespace CkLang.Compiler.Ir;

/// <summary>
/// The <see cref="Size"/> bytes at <see cref="To"/> made equal to those at <see cref="From"/>: all copied, or with a
/// <see cref="Count"/>, <see cref="Head"/> bytes and <see cref="Stride"/> more for each count it holds copied and the
/// rest zeroed.
/// </summary>
public sealed record IrCopy(IrLocation From, IrLocation To, int Size, IrPlace? Count, int Stride, int Head) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCopy(this);
}
