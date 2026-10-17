namespace CkLang.Compiler.Ir;

/// <summary>
/// The bytes at <see cref="From"/> copied to <see cref="To"/> as they lie: <see cref="Size"/> of them, and
/// <see cref="Stride"/> more for each count the scalar at <see cref="Count"/> holds when one is given.
/// </summary>
public sealed record IrCopy(IrLocation From, IrLocation To, int Size, IrPlace? Count, int Stride) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCopy(this);
}
