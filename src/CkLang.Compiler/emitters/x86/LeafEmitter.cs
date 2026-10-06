using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits each Floor leaf as x86, keyed by the checker's <see cref="FloorLeaves"/> entry. The left operand goes through
/// %rax and the right through %rcx. A word holds every value of the type the leaf works at, sign- or zero-extended, so
/// the signed orders answer the unsigned comparisons too, and a 64-bit shift or quotient of a narrower value is exact.
/// </summary>
public sealed class LeafEmitter(AsmWriter writer, Addresses addresses, Func<string, string> newLabel)
{
    private const int WordBits = 64;
    private const string DivideStem = "divide";
    private const string DividedStem = "divided";

    private readonly AsmWriter _writer = writer;
    private readonly Addresses _addresses = addresses;
    private readonly Func<string, string> _newLabel = newLabel;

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
        _writer.Op(Mov, Rax, _addresses.Slot(leaf.Target));
    }

    private static string Raise(IrRaiseKind kind) => X86Emitter.RaiseSymbol(kind);

    private void Apply(IrLeaf leaf, string mnemonic, bool overflows)
    {
        _writer.Op(Mov, _addresses.Slot(leaf.Left), Rax);
        _writer.Op(mnemonic, _addresses.Slot(leaf.Right), Rax);
        if (overflows)
        {
            _writer.Op(Jo, Raise(IrRaiseKind.IntegerOverflow));
        }
    }

    private void Compare(IrLeaf leaf, string set)
    {
        _writer.Op(Mov, _addresses.Slot(leaf.Left), Rax);
        _writer.Op(Cmp, _addresses.Slot(leaf.Right), Rax);
        _writer.Op(set, Al);
        _writer.Op(Movzbq, Al, Rax);
    }

    /// <summary>The divisor in %rcx, which raises when it is zero, and the dividend in %rax.</summary>
    private void Operands(IrLeaf leaf)
    {
        _writer.Op(Mov, _addresses.Slot(leaf.Right), Rcx);
        _writer.Op(Test, Rcx, Rcx);
        _writer.Op(Je, Raise(IrRaiseKind.DivideByZero));
        _writer.Op(Mov, _addresses.Slot(leaf.Left), Rax);
    }

    /// <summary>
    /// `idiv` faults on the one quotient past the word, MIN / -1, so a divisor of -1 never reaches it: the quotient is
    /// the negation, which raises on MIN, and the remainder is 0.
    /// </summary>
    private void SignedDivide(IrLeaf leaf, bool remainder)
    {
        var divide = _newLabel(DivideStem);
        var divided = _newLabel(DividedStem);
        Operands(leaf);
        _writer.Op(Cmp, AsmWriter.Immediate(-1), Rcx);
        _writer.Op(Jne, divide);
        if (remainder)
        {
            _writer.Op(Mov, AsmWriter.Immediate(0), Rax);
        }
        else
        {
            _writer.Op(Neg, Rax);
            _writer.Op(Jo, Raise(IrRaiseKind.IntegerOverflow));
        }

        _writer.Op(Jmp, divided);
        _writer.Label(divide);
        _writer.Op(Cqo);
        _writer.Op(Idiv, Rcx);
        Remainder(remainder);
        _writer.Label(divided);
    }

    private void UnsignedDivide(IrLeaf leaf, bool remainder)
    {
        Operands(leaf);
        _writer.Op(Mov, AsmWriter.Immediate(0), Rdx);
        _writer.Op(Div, Rcx);
        Remainder(remainder);
    }

    private void Remainder(bool remainder)
    {
        if (remainder)
        {
            _writer.Op(Mov, Rdx, Rax);
        }
    }

    /// <summary>
    /// An amount outside 0 up to the width raises; unsigned, a negative amount compares above it. A left shift keeps
    /// the low bits of a narrower type and extends them back to the word, so bits shifted out are gone.
    /// </summary>
    private void Shift(IrLeaf leaf, string mnemonic)
    {
        _writer.Op(Mov, _addresses.Slot(leaf.Right), Rcx);
        _writer.Op(Cmp, AsmWriter.Immediate(leaf.At.Bits), Rcx);
        _writer.Op(Jae, Raise(IrRaiseKind.ShiftPastWidth));
        _writer.Op(Mov, _addresses.Slot(leaf.Left), Rax);
        _writer.Op(mnemonic, Cl, Rax);
        if (mnemonic == Shl && leaf.At.Bits < WordBits)
        {
            var spare = AsmWriter.Immediate(WordBits - leaf.At.Bits);
            _writer.Op(Shl, spare, Rax);
            _writer.Op(leaf.At.Signed ? Sar : Shr, spare, Rax);
        }
    }
}
