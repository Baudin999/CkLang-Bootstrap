using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits each Floor leaf as x86, keyed by the checker's <see cref="FloorLeaves"/> entry. Each row answers the register
/// its result is in. A leaf whose target lives in a register computes there, unless a division needs %rax or the right
/// operand lives there too; any other leaf computes in %rax. The right operand goes through %rcx, or is an immediate. A
/// leaf that raises may clobber its target first: a raise never returns. A word holds every value of the type the leaf works at, sign-
/// or zero-extended, so a 64-bit shift or quotient of a narrower value is exact; <see cref="Comparisons"/> compares.
/// </summary>
public sealed class LeafEmitter(EmitTarget target, Func<string, string> newLabel)
{
    private const int WordBits = 64;
    private const string DivideStem = "divide";
    private const string DividedStem = "divided";

    private static readonly IReadOnlyDictionary<FloorLeaf, Func<LeafEmitter, IrLeaf, string>> Emitters =
        new Dictionary<FloorLeaf, Func<LeafEmitter, IrLeaf, string>>
        {
            [FloorLeaves.Add] = (emitter, leaf) => emitter.Apply(leaf, X86Names.Add, overflows: true),
            [FloorLeaves.Subtract] = (emitter, leaf) => emitter.Apply(leaf, Sub, overflows: true),
            [FloorLeaves.Multiply] = (emitter, leaf) => emitter.Apply(leaf, Imul, overflows: true),
            [FloorLeaves.SignedDivide] = (emitter, leaf) => emitter.SignedDivide(leaf, remainder: false),
            [FloorLeaves.UnsignedDivide] = (emitter, leaf) => emitter.UnsignedDivide(leaf, remainder: false),
            [FloorLeaves.SignedRemainder] = (emitter, leaf) => emitter.SignedDivide(leaf, remainder: true),
            [FloorLeaves.UnsignedRemainder] = (emitter, leaf) => emitter.UnsignedDivide(leaf, remainder: true),
            [FloorLeaves.And] = (emitter, leaf) => emitter.Apply(leaf, And, overflows: false),
            [FloorLeaves.Or] = (emitter, leaf) => emitter.Apply(leaf, Or, overflows: false),
            [FloorLeaves.Xor] = (emitter, leaf) => emitter.Apply(leaf, Xor, overflows: false),
            [FloorLeaves.ShiftLeft] = (emitter, leaf) => emitter.Shift(leaf, Shl),
            [FloorLeaves.SignedShiftRight] = (emitter, leaf) => emitter.Shift(leaf, Sar),
            [FloorLeaves.UnsignedShiftRight] = (emitter, leaf) => emitter.Shift(leaf, Shr),
        };

    /// <summary>A comparison writes its condition as 1 or 0; any other leaf goes by its row.</summary>
    public void Emit(IrLeaf leaf)
    {
        var result = FloorLeaves.Compares(leaf.Leaf) ? Compare(leaf) : Emitters[leaf.Leaf](this, leaf);
        var home = target.Slot(leaf.Target);
        if (result != home)
        {
            target.Writer.Op(Mov, result, home);
        }
    }

    private static string Raise(IrRaiseKind kind) => X86Emitter.RaiseSymbol(kind);

    /// <summary>The target's register, or %rax when the target lives in memory or <paramref name="read"/> is read from it.</summary>
    private string Into(IrLeaf leaf, IrOperand? read = null)
    {
        var register = target.Register(leaf.Target);
        return register is null || (read is { } word && target.Register(word) == register) ? Rax : register;
    }

    /// <summary>Loading the left word into the target would overwrite a right word that lives there.</summary>
    private string Apply(IrLeaf leaf, string mnemonic, bool overflows)
    {
        var into = Into(leaf, leaf.Right);
        target.Load(leaf.Left, into);
        target.Writer.Op(mnemonic, target.Operand(leaf.Right, Rcx), into);
        if (overflows)
        {
            target.Writer.Op(Jo, Raise(IrRaiseKind.IntegerOverflow));
        }

        return into;
    }

    private string Compare(IrLeaf leaf)
    {
        var into = Into(leaf);
        var low = Registers.Named(into, ByteBytes);
        Comparisons.Compare(target, leaf.Left, leaf.Right);
        target.Writer.Op(Set + Comparisons.Condition(leaf.Leaf), low);
        target.Writer.Op(Movzbq, low, into);
        return into;
    }

    /// <summary>The divisor in %rcx, which raises when it is zero, and the dividend in %rax.</summary>
    private void Operands(IrLeaf leaf)
    {
        target.Load(leaf.Right, Rcx);
        target.Writer.Op(Test, Rcx, Rcx);
        target.Writer.Op(Je, Raise(IrRaiseKind.DivideByZero));
        target.Load(leaf.Left, Rax);
    }

    /// <summary>
    /// `idiv` faults on the one quotient past the word, MIN / -1, so a divisor of -1 never reaches it: the quotient is
    /// the negation, which raises on MIN, and the remainder is 0.
    /// </summary>
    private string SignedDivide(IrLeaf leaf, bool remainder)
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
        return Rax;
    }

    private string UnsignedDivide(IrLeaf leaf, bool remainder)
    {
        Operands(leaf);
        target.Writer.Op(Mov, AsmWriter.Immediate(0), Rdx);
        target.Writer.Op(Div, Rcx);
        Remainder(remainder);
        return Rax;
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
    private string Shift(IrLeaf leaf, string mnemonic)
    {
        target.Load(leaf.Right, Rcx);
        target.Writer.Op(Cmp, AsmWriter.Immediate(leaf.At.Bits), Rcx);
        target.Writer.Op(Jae, Raise(IrRaiseKind.ShiftPastWidth));
        var into = Into(leaf);
        target.Load(leaf.Left, into);
        target.Writer.Op(mnemonic, Cl, into);
        if (mnemonic == Shl && leaf.At.Bits < WordBits)
        {
            var spare = AsmWriter.Immediate(WordBits - leaf.At.Bits);
            target.Writer.Op(Shl, spare, into);
            target.Writer.Op(leaf.At.Signed ? Sar : Shr, spare, into);
        }

        return into;
    }
}
