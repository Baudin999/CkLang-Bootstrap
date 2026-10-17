using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Raises <see cref="RaiseKind.WritePastLength"/> unless element <see cref="Index"/> lies below the live length at
/// <see cref="Length"/>, or at it on a list below <see cref="Capacity"/>. It changes nothing. The index is compared
/// unsigned.
/// </summary>
public sealed record IrCheckWrite(IrOperand Index, IrPlace Length, int Capacity) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCheckWrite(this);
}
