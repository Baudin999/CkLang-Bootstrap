using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Raises <see cref="Kind"/> unless the index lies below <see cref="Capacity"/>. The index is compared unsigned, so a
/// negative one lies outside too. It changes nothing.
/// </summary>
public sealed record IrCheckBound(IrOperand Index, int Capacity, RaiseKind Kind) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCheckBound(this);
}
