using CkLang.Compiler.Checker;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `target = leaf(left, right)`: one Floor leaf over two words at the integer type <paramref name="At"/>, which a word
/// holds. A comparison answers 1 or 0. The leaf's own raises are part of it: a zero divisor, a signed quotient past the
/// word, and a shift amount outside the width; a sum, difference or product past the word raises
/// <see cref="IrRaiseKind.IntegerOverflow"/>. A leaf reads both words before it writes its target, so the target may be
/// one of them, or the slot of the local its value goes to.
/// </summary>
public sealed record IrLeaf(FloorLeaf Leaf, IntegerType At, IrSlot Target, IrOperand Left, IrOperand Right) : IrInstruction
{
    /// <summary>Whether the lowering proved the result fits the word, so a sum past it is never checked for.</summary>
    public bool Fits { get; init; }

    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitLeaf(this);
}
