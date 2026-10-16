using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// One Floor operation over its operands at the integer format <see cref="At"/>, two for an operation over two values
/// and one for an operation over one. A comparison answers 1 or 0. The operation's own raises are part of it: a zero
/// divisor, a signed quotient past the word, a shift amount outside the width, and a sum, difference, product or
/// negation past the signed 64-bit word. A result past <see cref="At"/> but inside the word is a
/// <see cref="MirCheckFits"/> of its own.
/// </summary>
public sealed record MirLeaf(FloorOperation Operation, IntegerFormat At, IReadOnlyList<MirOperand> Arguments) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitLeaf(this);
}
