using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// One IEEE 754 operation over float operands, two for an operation over two values and one for `FloatNegate`, each a
/// value of the float type the operation works at. Its answer is the one IEEE 754 gives: rounded to the format, a NaN
/// or an infinity where IEEE 754 answers one, never a raise, so it carries no check. A comparison answers 1 or 0, and
/// holds of a NaN only for `FloatNotEqual`.
/// </summary>
public sealed record MirFloat(FloorOperation Operation, IReadOnlyList<MirOperand> Arguments) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitFloat(this);
}
