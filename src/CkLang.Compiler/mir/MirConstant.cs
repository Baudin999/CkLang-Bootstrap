using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>A value the checker settled, exactly, and <see cref="Type"/>, the type that holds it.</summary>
public sealed record MirConstant(Int128 Value, TypeId Type) : MirOperand
{
    public override T Accept<T>(IMirOperandVisitor<T> visitor) => visitor.VisitConstant(this);
}
