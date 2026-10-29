using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// One Floor operation over its operands at the integer format <see cref="At"/>, two for an operation over two values
/// and one for an operation over one, each a value of the type the leaf works at but a shift's amount, which may be of
/// any integer type. A comparison answers 1 or 0, signed or unsigned as its operation says. The operation's own raises
/// are part of it: a zero divisor, a shift amount outside the width, and a sum, difference, product, negation or signed
/// quotient past <see cref="IntegerFormat.Answers"/> of its format. A result past a narrower <see cref="At"/> but
/// inside the signed word is a <see cref="MirCheckFits"/> of its own.
/// </summary>
public sealed record MirLeaf(FloorOperation Operation, IntegerFormat At, IReadOnlyList<MirOperand> Arguments) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitLeaf(this);
}
