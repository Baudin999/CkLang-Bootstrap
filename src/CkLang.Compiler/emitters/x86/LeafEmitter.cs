using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits each Floor leaf as x86, keyed by its <see cref="FloorOperation"/>. Each row answers the register its result is
/// in. A leaf whose target lives in a register computes there, unless a division needs %rax or the right operand lives
/// there too; any other leaf computes in %rax. The right operand goes through %rcx, or is an immediate. A leaf that
/// raises may clobber its target first: a raise never returns. A word holds every value of the type the leaf works at,
/// sign- or zero-extended, so a 64-bit sum, difference, product, shift or quotient of a narrower value is exact, and a
/// u64 is its own 64 bits. A leaf raises on overflow, or goes on at the block <paramref name="destination"/> names for
/// the one that answers it, only on the flag LIR names, right after the instruction that sets it, and raises nothing
/// else: a divisor of 0 and a shift's amount outside the width were checked before the leaf. <see cref="Comparisons"/>
/// compares.
/// </summary>
public sealed class LeafEmitter(EmitTarget target, Func<string, string> newLabel, Func<IrLabel, string> destination)
{
    private const string DivideStem = "divide";
    private const string DividedStem = "divided";

    private static readonly IReadOnlyDictionary<FloorOperation, Func<LeafEmitter, IrLeaf, string>> Emitters =
        new Dictionary<FloorOperation, Func<LeafEmitter, IrLeaf, string>>
        {
            [FloorOperation.Add] = (emitter, leaf) => emitter.Apply(leaf, X86Names.Add),
            [FloorOperation.Subtract] = (emitter, leaf) => emitter.Apply(leaf, Sub),
            [FloorOperation.Multiply] = (emitter, leaf) =>
                leaf.RaisesOn == IrFlag.Carry ? emitter.UnsignedMultiply(leaf) : emitter.Apply(leaf, Imul),
            [FloorOperation.Negate] = (emitter, leaf) => emitter.Negate(leaf),
            [FloorOperation.SignedDivide] = (emitter, leaf) => emitter.SignedDivide(leaf, remainder: false),
            [FloorOperation.UnsignedDivide] = (emitter, leaf) => emitter.UnsignedDivide(leaf, remainder: false),
            [FloorOperation.SignedRemainder] = (emitter, leaf) => emitter.SignedDivide(leaf, remainder: true),
            [FloorOperation.UnsignedRemainder] = (emitter, leaf) => emitter.UnsignedDivide(leaf, remainder: true),
            [FloorOperation.And] = (emitter, leaf) => emitter.Apply(leaf, And),
            [FloorOperation.Or] = (emitter, leaf) => emitter.Apply(leaf, Or),
            [FloorOperation.Xor] = (emitter, leaf) => emitter.Apply(leaf, Xor),
            [FloorOperation.BitNot] = (emitter, leaf) => emitter.Flip(leaf),
            [FloorOperation.ShiftLeft] = (emitter, leaf) => emitter.Shift(leaf, Shl),
            [FloorOperation.SignedShiftRight] = (emitter, leaf) => emitter.Shift(leaf, Sar),
            [FloorOperation.UnsignedShiftRight] = (emitter, leaf) => emitter.Shift(leaf, Shr),
        };

    /// <summary>
    /// A comparison writes its condition as 1 or 0; any other leaf goes by its row. A leaf that wraps keeps the low bits
    /// of its format and extends them back to the word: the word's own low 64 bits are already the answer modulo 2^64.
    /// </summary>
    public void Emit(IrLeaf leaf)
    {
        var into = FloorOperations.Compares(leaf.Operation) ? Compare(leaf) : Emitters[leaf.Operation](this, leaf);
        if (leaf.Wraps)
        {
            Extend(leaf.At, into);
        }

        target.Settle(into, leaf.Target);
    }

    /// <summary>
    /// The left word, loaded into the register the target computes in, then <paramref name="mnemonic"/> with the right,
    /// then the jump on the flag the leaf raises on. The right word is read after the load, so a target register it
    /// lives in is not the one computed in.
    /// </summary>
    private string Apply(IrLeaf leaf, string mnemonic)
    {
        var into = target.Into(leaf.Target, leaf.Right);
        target.Load(leaf.Left, into);
        target.Writer.Op(mnemonic, target.Operand(leaf.Right, Rcx), into);
        Raise(leaf);
        return into;
    }

    /// <summary>
    /// The jump on the flag <see cref="IrLeaf.RaisesOn"/> names, when it names one: to where a jump to the block that
    /// answers the overflow goes, or else to the overflow's raise.
    /// </summary>
    private void Raise(IrLeaf leaf)
    {
        if (leaf.RaisesOn is not { } flag)
        {
            return;
        }

        var raise = leaf.Answers is { } answers ? destination(answers) : X86Emitter.RaiseSymbol(RaiseKind.IntegerOverflow);
        target.Writer.Op(flag == IrFlag.Overflow ? Jo : Jc, raise);
    }

    /// <summary>
    /// A product that raises on the carry: `mul` multiplies %rax by %rcx into the 128 bits of %rdx:%rax, and sets the
    /// carry when the high half %rdx is not zero, the product past the unsigned word. `imul` sets it by the signed
    /// word. The right word goes into %rcx first, then the left into %rax.
    /// </summary>
    private string UnsignedMultiply(IrLeaf leaf)
    {
        target.Load(leaf.Right, Rcx);
        target.Load(leaf.Left, Rax);
        target.Writer.Op(Mul, Rcx);
        Raise(leaf);
        return Rax;
    }

    /// <summary>The word, loaded into the register the target computes in, then <paramref name="mnemonic"/> on it alone.</summary>
    private string Unary(IrLeaf leaf, string mnemonic)
    {
        var into = target.Into(leaf.Target);
        target.Load(leaf.Arguments[0], into);
        target.Writer.Op(mnemonic, into);
        return into;
    }

    /// <summary>`neg` sets the overflow flag on the signed word's MIN, and the carry on any word but 0.</summary>
    private string Negate(IrLeaf leaf)
    {
        var into = Unary(leaf, Neg);
        Raise(leaf);
        return into;
    }

    /// <summary>
    /// `not` flips all 64 bits. A narrower signed value stays sign-extended; a narrower unsigned one keeps its own bits
    /// and is zero-extended back.
    /// </summary>
    private string Flip(IrLeaf leaf)
    {
        var into = Unary(leaf, Not);
        if (!leaf.At.Signed)
        {
            Extend(leaf.At, into);
        }

        return into;
    }

    private string Compare(IrLeaf leaf)
    {
        var into = target.Into(leaf.Target);
        var low = Registers.Named(into, Registers.ByteBits);
        Comparisons.Compare(target, leaf.Left, leaf.Right);
        target.Writer.Op(Set + Comparisons.Condition(leaf.Operation), low);
        target.Writer.Op(Movzbq, low, into);
        return into;
    }

    /// <summary>The divisor in %rcx, then the dividend in %rax.</summary>
    private void Operands(IrLeaf leaf)
    {
        target.Load(leaf.Right, Rcx);
        target.Load(leaf.Left, Rax);
    }

    /// <summary>
    /// `idiv` faults on the one quotient past the word, MIN / -1, so a divisor of -1 never reaches it: the quotient is
    /// the negation, which sets the overflow flag on MIN, and the remainder is 0.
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
            Raise(leaf);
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
    /// The amount in %rcx, which shifts by %cl. A left shift keeps the low bits of a narrower type and extends them
    /// back to the word, so bits shifted out are gone.
    /// </summary>
    private string Shift(IrLeaf leaf, string mnemonic)
    {
        target.Load(leaf.Right, Rcx);
        var into = target.Into(leaf.Target);
        target.Load(leaf.Left, into);
        target.Writer.Op(mnemonic, Cl, into);
        if (mnemonic == Shl)
        {
            Extend(leaf.At, into);
        }

        return into;
    }

    /// <summary>The low bits of <paramref name="into"/> that <paramref name="at"/> keeps, extended back to the word by its sign.</summary>
    private void Extend(IntegerFormat at, string into)
    {
        if (at.Bits < Registers.QuadBits)
        {
            var spare = AsmWriter.Immediate(Registers.QuadBits - at.Bits);
            target.Writer.Op(Shl, spare, into);
            target.Writer.Op(at.Signed ? Sar : Shr, spare, into);
        }
    }
}
