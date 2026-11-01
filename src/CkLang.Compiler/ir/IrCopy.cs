namespace CkLang.Compiler.Ir;

/// <summary>The <see cref="Size"/> bytes at <see cref="To"/> made equal to those at <see cref="From"/>.</summary>
public sealed record IrCopy(IrLocation From, IrLocation To, int Size) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCopy(this);
}
