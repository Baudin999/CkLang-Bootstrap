using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Raises <see cref="Kind"/> unless the word, read signed when <see cref="Signed"/> holds and unsigned else, is not 0
/// when <see cref="NonZero"/> holds and lies from <see cref="Min"/> to <see cref="Max"/>, compared the same way. A
/// bound that is null is one no word it checks lies past. It changes nothing.
/// </summary>
public sealed record IrCheckFits(IrOperand Value, bool Signed, bool NonZero, IrOperand.Constant? Min, IrOperand.Constant? Max, RaiseKind Kind)
    : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCheckFits(this);
}
