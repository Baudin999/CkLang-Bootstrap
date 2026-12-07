using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// `target = leaf(arguments)`: one Floor operation over its words at the integer format <paramref name="At"/>, which a
/// word holds, two words for a leaf over two values, as `iadd` is, and one for a leaf over one, as `ineg` is. A
/// comparison answers 1 or 0. A check before the leaf holds its divisor to not 0 and its shift's amount to the width.
/// The word written is the answer's low 64 bits; at a narrower format they hold the exact answer, read as the format is
/// signed. When the leaf <see cref="Checks"/> a flag, it goes on at the check's destination when the operation leaves
/// the flag set, its answer past the word: the stub of <see cref="RaiseKind.IntegerOverflow"/>, or the block that
/// answers the overflow. A leaf reads its words before it writes its target, so the target may be one of them, or the
/// slot of the local its value goes to. A leaf that raises may write its target first: a raise never returns, and the
/// block that answers the failure never reads the target.
/// </summary>
public sealed record IrLeaf(FloorOperation Operation, IntegerFormat At, IrSlot Target, IReadOnlyList<IrOperand> Arguments, IrFlagCheck? Checks)
    : IrInstruction
{
    /// <summary>
    /// Whether the word written is the answer's low bits of <see cref="At"/>, read as the format is signed: the answer
    /// taken modulo 2^bits into the format, at every width. A leaf that wraps raises on no flag.
    /// </summary>
    public bool Wraps { get; init; }

    public IrOperand Left => Arguments[0];

    /// <summary>The second word of a leaf over two values.</summary>
    public IrOperand Right => Arguments[1];

    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitLeaf(this);
}
