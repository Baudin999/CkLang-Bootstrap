using CkLang.Compiler.Hir.Checked;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Makes element Index writable. Below the live length it is already; at the length, on a list below its capacity,
/// the length grows by one, an append. Anything else raises <see cref="RaiseKind.WritePastLength"/>. The index is
/// compared unsigned.
/// </summary>
public sealed record IrReserveWrite(IrOperand Index, IrPlace Length, IrScalar LengthKind, int Capacity) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitReserveWrite(this);
}
