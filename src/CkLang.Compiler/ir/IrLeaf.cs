using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `target = leaf(arguments)`: one Floor leaf over its words at the integer type <paramref name="At"/>, which a word
/// holds, two words for a leaf over two values, as `iadd` is, and one for a leaf over one, as `ineg` is. A comparison
/// answers 1 or 0. The leaf's own raises are part of it: a zero divisor, a signed quotient past the word, and a shift
/// amount outside the width; a sum, difference, product or negation past the word raises
/// <see cref="IrRaiseKind.IntegerOverflow"/>. A leaf reads its words before it writes its target, so the target may be
/// one of them, or the slot of the local its value goes to.
/// </summary>
public sealed record IrLeaf(FloorLeaf Leaf, IntegerType At, IrSlot Target, IReadOnlyList<IrOperand> Arguments) : IrInstruction
{
    /// <summary>Whether the lowering proved the result fits the word, so a sum past it is never checked for.</summary>
    public bool Fits { get; init; }

    public IrOperand Left => Arguments[0];

    /// <summary>The second word of a leaf over two values.</summary>
    public IrOperand Right => Arguments[1];

    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitLeaf(this);
}
