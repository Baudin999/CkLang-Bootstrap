namespace CkLang.Compiler.Ir;

/// <summary>
/// Goes on at <see cref="Fails"/>, the stub of its raise, unless the index lies below <see cref="Capacity"/>. The index is compared unsigned, so a
/// negative one lies outside too. It changes nothing.
/// </summary>
public sealed record IrCheckBound(IrOperand Index, int Capacity, IrDestination Fails) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCheckBound(this);
}
