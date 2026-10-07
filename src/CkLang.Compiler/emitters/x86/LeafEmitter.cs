using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits each Floor leaf as x86, keyed by the checker's <see cref="FloorLeaves"/> entry. The left operand goes through
/// %rax and the right through %rcx. A word holds every value of the type the leaf works at, sign- or zero-extended, so
/// the signed orders answer the unsigned comparisons too, and a 64-bit shift or quotient of a narrower value is exact.
/// </summary>
public sealed class LeafEmitter(EmitTarget target, Func<string, string> newLabel)
{
    private const int WordBits = 64;
    private const string DivideStem = "divide";
    private const string DividedStem = "divided";

    private static readonly IReadOnlyDictionary<FloorLeaf, Action<LeafEmitter, IrLeaf>> Emitters =
        new Dictionary<FloorLeaf, Action<LeafEmitter, IrLeaf>>
        {
            [FloorLeaves.Add] = (emitter, leaf) => emitter.Apply(leaf, X86Names.Add, overflows: true),
            [FloorLeaves.Subtract] = (emitter, leaf) => emitter.Apply(leaf, Sub, overflows: true),
            [FloorLeaves.Multiply] = (emitter, leaf) => emitter.Apply(leaf, Imul, overflows: true),
            [FloorLeaves.SignedDivide] = (emitter, leaf) => emitter.SignedDivide(leaf, remainder: false),
            [FloorLeaves.UnsignedDivide] = (emitter, leaf) => emitter.UnsignedDivide(leaf, remainder: false),
            [FloorLeaves.SignedRemainder] = (emitter, leaf) => emitter.SignedDivide(leaf, remainder: true),
            [FloorLeaves.UnsignedRemainder] = (emitter, leaf) => emitter.UnsignedDivide(leaf, remainder: true),
            [FloorLeaves.Equal] = (emitter, leaf) => emitter.Compare(leaf, Sete),
            [FloorLeaves.NotEqual] = (emitter, leaf) => emitter.Compare(leaf, Setne),
            [FloorLeaves.SignedLess] = (emitter, leaf) => emitter.Compare(leaf, Setl),
            [FloorLeaves.SignedLessOrEqual] = (emitter, leaf) => emitter.Compare(leaf, Setle),
            [FloorLeaves.SignedGreater] = (emitter, leaf) => emitter.Compare(leaf, Setg),
            [FloorLeaves.SignedGreaterOrEqual] = (emitter, leaf) => emitter.Compare(leaf, Setge),
            [FloorLeaves.UnsignedLess] = (emitter, leaf) => emitter.Compare(leaf, Setl),
            [FloorLeaves.UnsignedLessOrEqual] = (emitter, leaf) => emitter.Compare(leaf, Setle),
            [FloorLeaves.UnsignedGreater] = (emitter, leaf) => emitter.Compare(leaf, Setg),
            [FloorLeaves.UnsignedGreaterOrEqual] = (emitter, leaf) => emitter.Compare(leaf, Setge),
            [FloorLeaves.And] = (emitter, leaf) => emitter.Apply(leaf, And, overflows: false),
            [FloorLeaves.Or] = (emitter, leaf) => emitter.Apply(leaf, Or, overflows: false),
            [FloorLeaves.Xor] = (emitter, leaf) => emitter.Apply(leaf, Xor, overflows: false),
            [FloorLeaves.ShiftLeft] = (emitter, leaf) => emitter.Shift(leaf, Shl),
            [FloorLeaves.SignedShiftRight] = (emitter, leaf) => emitter.Shift(leaf, Sar),
            [FloorLeaves.UnsignedShiftRight] = (emitter, leaf) => emitter.Shift(leaf, Shr),
        };

    public void Emit(IrLeaf leaf)
    {
        Emitters[leaf.Leaf](this, leaf);
        target.Writer.Op(Mov, Rax, target.Slot(leaf.Target));
    }

    private static string Raise(IrRaiseKind kind) => X86Emitter.RaiseSymbol(kind);

    private void Apply(IrLeaf leaf, string mnemonic, bool overflows)
    {
        target.Writer.Op(Mov, target.Slot(leaf.Left), Rax);
        target.Writer.Op(mnemonic, target.Slot(leaf.Right), Rax);
        if (overflows)
        {
            target.Writer.Op(Jo, Raise(IrRaiseKind.IntegerOverflow));
        }
    }

    private void Compare(IrLeaf leaf, string set)
    {
        target.Writer.Op(Mov, target.Slot(leaf.Left), Rax);
        target.Writer.Op(Cmp, target.Slot(leaf.Right), Rax);
        target.Writer.Op(set, Al);
        target.Writer.Op(Movzbq, Al, Rax);
    }

    /// <summary>The divisor in %rcx, which raises when it is zero, and the dividend in %rax.</summary>
    private void Operands(IrLeaf leaf)
    {
        target.Writer.Op(Mov, target.Slot(leaf.Right), Rcx);
        target.Writer.Op(Test, Rcx, Rcx);
        target.Writer.Op(Je, Raise(IrRaiseKind.DivideByZero));
        target.Writer.Op(Mov, target.Slot(leaf.Left), Rax);
    }

    /// <summary>
    /// `idiv` faults on the one quotient past the word, MIN / -1, so a divisor of -1 never reaches it: the quotient is
    /// the negation, which raises on MIN, and the remainder is 0.
    /// </summary>
    private void SignedDivide(IrLeaf leaf, bool remainder)
    {
        var divide = newLabel(DivideStem);
        var divided = newLabel(DividedStem);
        Operands(leaf);
        target.Writer.Op(Cmp, AsmWriter.Immediate(-1), Rcx);
        target.Writer.Op(Jne, divide);
        if (remainder)
        {
            target.Writer.Op(Mov, AsmWriter.Immediate(0), Rax);
        }
        else
        {
            target.Writer.Op(Neg, Rax);
            target.Writer.Op(Jo, Raise(IrRaiseKind.IntegerOverflow));
        }

        target.Writer.Op(Jmp, divided);
        target.Writer.Label(divide);
        target.Writer.Op(Cqo);
        target.Writer.Op(Idiv, Rcx);
        Remainder(remainder);
        target.Writer.Label(divided);
    }

    private void UnsignedDivide(IrLeaf leaf, bool remainder)
    {
        Operands(leaf);
        target.Writer.Op(Mov, AsmWriter.Immediate(0), Rdx);
        target.Writer.Op(Div, Rcx);
        Remainder(remainder);
    }

    private void Remainder(bool remainder)
    {
        if (remainder)
        {
            target.Writer.Op(Mov, Rdx, Rax);
        }
    }

    /// <summary>
    /// An amount outside 0 up to the width raises; unsigned, a negative amount compares above it. A left shift keeps
    /// the low bits of a narrower type and extends them back to the word, so bits shifted out are gone.
    /// </summary>
    private void Shift(IrLeaf leaf, string mnemonic)
    {
        target.Writer.Op(Mov, target.Slot(leaf.Right), Rcx);
        target.Writer.Op(Cmp, AsmWriter.Immediate(leaf.At.Bits), Rcx);
        target.Writer.Op(Jae, Raise(IrRaiseKind.ShiftPastWidth));
        target.Writer.Op(Mov, target.Slot(leaf.Left), Rax);
        target.Writer.Op(mnemonic, Cl, Rax);
        if (mnemonic == Shl && leaf.At.Bits < WordBits)
        {
            var spare = AsmWriter.Immediate(WordBits - leaf.At.Bits);
            target.Writer.Op(Shl, spare, Rax);
            target.Writer.Op(leaf.At.Signed ? Sar : Shr, spare, Rax);
        }
    }
}
