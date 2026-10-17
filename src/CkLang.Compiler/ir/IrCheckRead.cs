using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Raises <see cref="RaiseKind.ReadPastLength"/> unless the index lies below the live length at <see cref="Length"/>.
/// The index is compared unsigned, so a negative one is past the length too.
/// </summary>
public sealed record IrCheckRead(IrOperand Index, IrPlace Length) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCheckRead(this);
}
