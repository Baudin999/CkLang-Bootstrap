using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Raises <see cref="RaiseKind.IntegerOverflow"/> unless the word, a value of <see cref="Format"/>, lies from Min to
/// Max, which are values of it too: compared signed or unsigned as the format is.
/// </summary>
public sealed record IrNarrow(IrOperand Value, IntegerFormat Format, IrOperand.Constant Min, IrOperand.Constant Max) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitNarrow(this);
}
