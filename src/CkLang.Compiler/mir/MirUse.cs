namespace CkLang.Compiler.Mir;

/// <summary>The value of an operand, as it is.</summary>
public sealed record MirUse(MirOperand Operand) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitUse(this);
}
