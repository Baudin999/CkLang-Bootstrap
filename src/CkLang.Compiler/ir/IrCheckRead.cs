using CkLang.Compiler.Hir.Checked;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Raises <see cref="RaiseKind.ReadPastLength"/> unless the index lies below the live length. The index is compared
/// unsigned, so a negative one is past the length too.
/// </summary>
public sealed record IrCheckRead(IrOperand Index, IrPlace Length, IrScalar LengthKind) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitCheckRead(this);
}
