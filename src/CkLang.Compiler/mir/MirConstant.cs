using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// A value the checker settled, exactly, and <see cref="Type"/>, the type that holds it: an integer's or a Bool's
/// value, or a float's IEEE 754 encoding, its bits read as an unsigned integer.
/// </summary>
public sealed record MirConstant(Int128 Value, TypeId Type) : MirOperand
{
    public override T Accept<T>(IMirOperandVisitor<T> visitor) => visitor.VisitConstant(this);
}
