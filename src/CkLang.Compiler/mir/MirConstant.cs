using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Mir;

/// <summary>A value the checker settled, which the signed 64-bit word holds.</summary>
public sealed record MirConstant(long Value) : MirOperand
{
    /// <summary>
    /// The constant of <paramref name="value"/>. The checker refuses a known value past the word, so one here is a
    /// compiler bug.
    /// </summary>
    public static MirConstant Of(Int128 value) =>
        IntegerType.LoweringWord.Holds(value)
            ? new((long)value)
            : throw new InvalidOperationException($"compiler bug: the checker let through the value {value}, past the signed 64-bit word");

    public override T Accept<T>(IMirOperandVisitor<T> visitor) => visitor.VisitConstant(this);
}
