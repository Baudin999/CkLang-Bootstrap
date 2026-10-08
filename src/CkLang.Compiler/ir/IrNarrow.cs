namespace CkLang.Compiler.Ir;

/// <summary>Raises <see cref="IrRaiseKind.IntegerOverflow"/> unless the word lies from Min to Max.</summary>
public sealed record IrNarrow(IrOperand Value, long Min, long Max) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitNarrow(this);
}
