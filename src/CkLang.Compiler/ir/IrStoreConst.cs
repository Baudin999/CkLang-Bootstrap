namespace CkLang.Compiler.Ir;

/// <summary>Writes a constant into the scalar at a place: a literal's length or one of its bytes.</summary>
public sealed record IrStoreConst(IrPlace Target, long Value, IrScalar Kind) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitStoreConst(this);
}
