using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Mir;

/// <summary>
/// One Floor leaf over its operands at the integer type <see cref="At"/>, two for a leaf over two values and one for a
/// leaf over one. A comparison answers 1 or 0. The leaf's own raises are part of it: a zero divisor, a signed quotient
/// past the word, a shift amount outside the width, and a sum, difference, product or negation past the signed 64-bit
/// word. A result past <see cref="At"/> but inside the word is a <see cref="MirCheckFits"/> of its own.
/// </summary>
public sealed record MirLeaf(FloorLeaf Leaf, IntegerType At, IReadOnlyList<MirOperand> Arguments) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitLeaf(this);
}
