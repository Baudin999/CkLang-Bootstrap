namespace CkLang.Compiler.Ir;

/// <summary><see cref="Size"/> bytes at <see cref="To"/> set to zero.</summary>
public sealed record IrZero(IrLocation To, int Size) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitZero(this);
}
