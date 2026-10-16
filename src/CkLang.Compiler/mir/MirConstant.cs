namespace CkLang.Compiler.Mir;

/// <summary>A value the checker settled, which the signed 64-bit word holds.</summary>
public sealed record MirConstant(long Value) : MirOperand
{
    public override T Accept<T>(IMirOperandVisitor<T> visitor) => visitor.VisitConstant(this);
}
