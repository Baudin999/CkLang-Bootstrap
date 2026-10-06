namespace CkLang.Compiler.Ir;

/// <summary>Copies <see cref="Bytes"/> bytes from one place to another: a record, a list or a string, inline.</summary>
public sealed record IrCopy(IrPlace Target, IrPlace Source, int Bytes) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCopy(this);
}
