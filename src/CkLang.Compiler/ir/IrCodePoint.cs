namespace CkLang.Compiler.Ir;

/// <summary>
/// The code point <see cref="Label"/> inside a block, where an <see cref="IrJumpWhen"/> of the block goes on. It does
/// nothing and takes no byte of the code.
/// </summary>
public sealed record IrCodePoint(IrLabel Label) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCodePoint(this);
}
