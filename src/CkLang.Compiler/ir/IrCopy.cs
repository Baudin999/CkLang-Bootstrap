namespace CkLang.Compiler.Ir;

/// <summary>The <see cref="Size"/> bytes at <see cref="From"/> copied to <see cref="To"/> as they lie.</summary>
public sealed record IrCopy(IrLocation From, IrLocation To, int Size) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCopy(this);
}
