namespace CkLang.Compiler.Ir;

/// <summary>
/// Goes on at <see cref="Fails"/> unless the word, read signed when <see cref="Signed"/> holds and unsigned else, is
/// not 0 when <see cref="NonZero"/> holds and lies from <see cref="Min"/> to <see cref="Max"/>, compared the same way:
/// a raise's stub, or the block that answers the failure. A bound that is null is one no word it checks lies past. It
/// changes nothing.
/// </summary>
public sealed record IrCheckFits(IrOperand Value, bool Signed, bool NonZero, IrOperand.Constant? Min, IrOperand.Constant? Max, IrDestination Fails)
    : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCheckFits(this);
}
