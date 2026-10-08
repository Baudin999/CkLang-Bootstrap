namespace CkLang.Compiler.Ir;

/// <summary>Raises <see cref="IrRaiseKind.IntegerOverflow"/> unless the word lies from Min to Max.</summary>
public sealed record IrNarrow(IrOperand Value, IrOperand.Constant Min, IrOperand.Constant Max) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitNarrow(this);
}
