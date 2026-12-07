using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// One Floor operation over its operands at the integer format <see cref="At"/>, two for an operation over two values
/// and one for an operation over one, each a value of the type the leaf works at but a shift's amount, which may be of
/// any integer type, and a rounding's operand, a float. A comparison answers 1 or 0, signed or unsigned as its
/// operation says. Its answer is the exact integer the operation gives, at every width; a rounding's is the integer its
/// float rounds to, which a NaN and an infinity have none of. <see cref="Fits"/> is the leaf's own check: the claim its
/// answer fits, which it holds the answer to before it writes the local it is assigned to, or null for a leaf whose
/// answer needs no check. Every sum, difference, product, negation, signed quotient and rounding carries one, the
/// claim that its answer fits <see cref="At"/>, until the proofs prove it, but one an earlier layer proved fits, as the
/// count of a comprehension, whose yields the checker bounds by its list's capacity; any leaf whose value narrows to a
/// smaller integer type carries the claim that it fits that type. A quotient's or a remainder's divisor and a shift's
/// amount are held to their own claims by a <see cref="MirCheckFits"/> before the leaf, so the leaf runs only on a
/// divisor that is not 0 and an amount from 0 up to the width less 1.
/// </summary>
public sealed record MirLeaf(FloorOperation Operation, IntegerFormat At, IReadOnlyList<MirOperand> Arguments, MirFits? Fits) : MirRvalue
{
    /// <summary>
    /// Whether its answer is the exact one taken modulo 2^bits of <see cref="At"/> into the values At holds, as two's
    /// complement keeps the low bits: the answer `T::wrap(e)` cuts a failed claim back to. A leaf that wraps carries no
    /// claim, since every answer it gives fits.
    /// </summary>
    public bool Wraps { get; init; }

    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitLeaf(this);
}
