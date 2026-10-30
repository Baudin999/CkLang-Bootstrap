using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// One Floor operation over its operands at the integer format <see cref="At"/>, two for an operation over two values
/// and one for an operation over one, each a value of the type the leaf works at but a shift's amount, which may be of
/// any integer type. A comparison answers 1 or 0, signed or unsigned as its operation says. Its answer is the exact
/// integer the operation gives, at every width. <see cref="Fits"/> is the leaf's own check: the claim its answer fits,
/// which it holds the answer to before it writes the local it is assigned to, or null for a leaf whose answer needs no
/// check. Every sum, difference, product, negation and signed quotient carries one, the claim that its answer fits
/// <see cref="At"/>, until the proofs prove it; any leaf whose value narrows to a smaller integer type carries the
/// claim that it fits that type. A zero divisor and a shift amount outside the width raise as part of the operation.
/// </summary>
public sealed record MirLeaf(FloorOperation Operation, IntegerFormat At, IReadOnlyList<MirOperand> Arguments, MirFits? Fits) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitLeaf(this);
}
