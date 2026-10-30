namespace CkLang.Compiler.Ir;

/// <summary>
/// Return a word to the caller, or none when null: a function that returns a float returns it in %xmm0, which an
/// instruction before the return wrote. <see cref="Point"/> names the code point where the return begins, while the
/// frame still holds every slot, which the inspector of a compiler test pauses the program at.
/// </summary>
public sealed record IrReturn(IrOperand? Value, IrLabel Point) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitReturn(this);
}
