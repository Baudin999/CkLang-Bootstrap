using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `target = leaf(arguments)`: one Floor operation over its words at the integer format <paramref name="At"/>, which a
/// word holds, two words for a leaf over two values, as `iadd` is, and one for a leaf over one, as `ineg` is. A comparison
/// answers 1 or 0. The leaf's own raises are part of it: a zero divisor and a shift amount outside the width; a sum,
/// difference, product, negation or signed quotient past <see cref="IntegerFormat.Answers"/> of its format raises
/// <see cref="RaiseKind.IntegerOverflow"/>, by the unsigned rule at u64 and the signed rule at any other format. A leaf
/// reads its words before it writes its target, so the target may be one of them, or the slot of the local its value
/// goes to.
/// </summary>
public sealed record IrLeaf(FloorOperation Operation, IntegerFormat At, IrSlot Target, IReadOnlyList<IrOperand> Arguments) : IrInstruction
{
    public IrOperand Left => Arguments[0];

    /// <summary>The second word of a leaf over two values.</summary>
    public IrOperand Right => Arguments[1];

    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitLeaf(this);
}
