using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Raises <see cref="RaiseKind.IntegerOverflow"/> unless the word, read signed or unsigned as <see cref="Format"/> is,
/// lies from <see cref="Min"/> to <see cref="Max"/>, compared the same way. A bound that is null is the word's own end,
/// which no word lies past.
/// </summary>
public sealed record IrNarrow(IrOperand Value, IntegerFormat Format, IrOperand.Constant? Min, IrOperand.Constant? Max) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitNarrow(this);
}
