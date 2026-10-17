using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Makes element <see cref="Index"/> writable. Below the live length at <see cref="Length"/> it is already; at the
/// length, on a list below <see cref="Capacity"/>, the length grows by one, an append. Anything else raises
/// <see cref="RaiseKind.WritePastLength"/>. The index is compared unsigned.
/// </summary>
public sealed record IrReserveWrite(IrOperand Index, IrPlace Length, int Capacity) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitReserveWrite(this);
}
