using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.ToLir.MachineCode;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Selects the code of each Floor leaf, keyed by its <see cref="FloorOperation"/>. Each row answers the register its
/// result is in. A leaf whose target lives in a register computes there, unless a division needs %rax or the right
/// operand lives there too; any other leaf computes in %rax. The right operand goes through %rcx, or is an immediate.
/// `mul`, `div` and `idiv` take %rax and %rdx as the machine fixes them, and a shift takes its amount in %cl. A leaf
/// that raises may clobber its target first: a raise never returns. A word holds every value of the type the leaf
/// works at, sign- or zero-extended, so a 64-bit sum, difference, product, shift or quotient of a narrower value is
/// exact, and a u64 is its own 64 bits. A leaf jumps to its flag check's destination on the flag LIR names, right after
/// the instruction that sets it, and checks nothing else: a divisor of 0 and a shift's amount outside the width were
/// checked before the leaf. <see cref="Comparisons"/> compares.
/// </summary>
public sealed class LeafSelection(MachineCode code, SlotOperands operands)
{
    private const string DivideStem = "divide";
    private const string DividedStem = "divided";

    private static readonly IReadOnlyDictionary<FloorOperation, Func<LeafSelection, IrLeaf, IrRegister>> Rows =
        new Dictionary<FloorOperation, Func<LeafSelection, IrLeaf, IrRegister>>
        {
            [FloorOperation.Add] = (selection, leaf) => selection.Apply(leaf, IrOpcode.Add),
            [FloorOperation.Subtract] = (selection, leaf) => selection.Apply(leaf, IrOpcode.Sub),
            [FloorOperation.Multiply] = (selection, leaf) => selection.Multiply(leaf),
            [FloorOperation.Negate] = (selection, leaf) => selection.Negate(leaf),
            [FloorOperation.SignedDivide] = (selection, leaf) => selection.SignedDivide(leaf, remainder: false),
            [FloorOperation.UnsignedDivide] = (selection, leaf) => selection.UnsignedDivide(leaf, remainder: false),
            [FloorOperation.SignedRemainder] = (selection, leaf) => selection.SignedDivide(leaf, remainder: true),
            [FloorOperation.UnsignedRemainder] = (selection, leaf) => selection.UnsignedDivide(leaf, remainder: true),
            [FloorOperation.And] = (selection, leaf) => selection.Apply(leaf, IrOpcode.And),
            [FloorOperation.Or] = (selection, leaf) => selection.Apply(leaf, IrOpcode.Or),
            [FloorOperation.Xor] = (selection, leaf) => selection.Apply(leaf, IrOpcode.Xor),
            [FloorOperation.BitNot] = (selection, leaf) => selection.Flip(leaf),
            [FloorOperation.ShiftLeft] = (selection, leaf) => selection.Shift(leaf, IrOpcode.Shl),
            [FloorOperation.SignedShiftRight] = (selection, leaf) => selection.Shift(leaf, IrOpcode.Sar),
            [FloorOperation.UnsignedShiftRight] = (selection, leaf) => selection.Shift(leaf, IrOpcode.Shr),
        };

    /// <summary>
    /// A comparison writes its condition as 1 or 0; any other leaf goes by its row. A leaf that wraps keeps the low bits
    /// of its format and extends them back to the word: the word's own low 64 bits are already the answer modulo 2^64.
    /// </summary>
    public void Select(IrLeaf leaf)
    {
        IrRegister into;
        if (FloorOperations.Compares(leaf.Operation))
        {
            into = Compare(leaf);
        }
        else
        {
            into = Rows[leaf.Operation](this, leaf);
        }

        if (leaf.Wraps)
        {
            Extend(leaf.At, into);
        }

        operands.Settle(into, leaf.Target);
    }

    /// <summary>
    /// The left word, loaded into the register the target computes in, then <paramref name="opcode"/> with the right,
    /// then the jump on the flag the leaf raises on. The right word is read after the load, so a target register it
    /// lives in is not the one computed in.
    /// </summary>
    private IrRegister Apply(IrLeaf leaf, IrOpcode opcode)
    {
        var into = operands.Into(leaf.Target, leaf.Right);
        operands.Load(leaf.Left, into);
        code.Op(opcode, operands.Operand(leaf.Right, IrRegister.Rcx), Quad(into));
        Raise(leaf);
        return into;
    }

    /// <summary>The jump on the flag <see cref="IrLeaf.Checks"/> names, when the leaf checks one, to the check's destination.</summary>
    private void Raise(IrLeaf leaf)
    {
        if (leaf.Checks is not { } check)
        {
            return;
        }

        var condition = IrCondition.Carry;
        if (check.Flag == IrFlag.Overflow)
        {
            condition = IrCondition.Overflow;
        }

        code.JumpWhen(condition, check.Fails);
    }

    /// <summary>A product that raises on the carry is unsigned; any other is `imul`, which sets the flags by the signed word.</summary>
    private IrRegister Multiply(IrLeaf leaf)
    {
        if (leaf.Checks?.Flag == IrFlag.Carry)
        {
            return UnsignedMultiply(leaf);
        }

        return Apply(leaf, IrOpcode.Imul);
    }

    /// <summary>
    /// A product that raises on the carry: `mul` multiplies %rax by %rcx into the 128 bits of %rdx:%rax, and sets the
    /// carry when the high half %rdx is not zero, the product past the unsigned word. The right word goes into %rcx
    /// first, then the left into %rax.
    /// </summary>
    private IrRegister UnsignedMultiply(IrLeaf leaf)
    {
        operands.Load(leaf.Right, IrRegister.Rcx);
        operands.Load(leaf.Left, IrRegister.Rax);
        code.Op(IrOpcode.Mul, Quad(IrRegister.Rcx));
        Raise(leaf);
        return IrRegister.Rax;
    }

    /// <summary>The word, loaded into the register the target computes in, then <paramref name="opcode"/> on it alone.</summary>
    private IrRegister Unary(IrLeaf leaf, IrOpcode opcode)
    {
        var into = operands.Into(leaf.Target);
        operands.Load(leaf.Arguments[0], into);
        code.Op(opcode, Quad(into));
        return into;
    }

    /// <summary>`neg` sets the overflow flag on the signed word's MIN, and the carry on any word but 0.</summary>
    private IrRegister Negate(IrLeaf leaf)
    {
        var into = Unary(leaf, IrOpcode.Neg);
        Raise(leaf);
        return into;
    }

    /// <summary>
    /// `not` flips all 64 bits. A narrower signed value stays sign-extended; a narrower unsigned one keeps its own bits
    /// and is zero-extended back.
    /// </summary>
    private IrRegister Flip(IrLeaf leaf)
    {
        var into = Unary(leaf, IrOpcode.Not);
        if (!leaf.At.Signed)
        {
            Extend(leaf.At, into);
        }

        return into;
    }

    /// <summary>The words compared, the condition `set` into the low byte of the register the target computes in, and that byte zero-extended.</summary>
    private IrRegister Compare(IrLeaf leaf)
    {
        var into = operands.Into(leaf.Target);
        var low = Named(into, Word.ByteBits);
        Comparisons.Compare(code, operands, leaf.Left, leaf.Right);
        code.Set(Comparisons.Condition(leaf.Operation), low);
        code.Op(IrOpcode.Movzbq, low, Quad(into));
        return into;
    }

    /// <summary>The divisor in %rcx, then the dividend in %rax, where `div` and `idiv` read it.</summary>
    private void Operands(IrLeaf leaf)
    {
        operands.Load(leaf.Right, IrRegister.Rcx);
        operands.Load(leaf.Left, IrRegister.Rax);
    }

    /// <summary>
    /// `idiv` faults on the one quotient past the word, MIN / -1, so a divisor of -1 never reaches it: the quotient is
    /// the negation, which sets the overflow flag on MIN, and the remainder is 0. `cqo` extends %rax's sign into %rdx.
    /// </summary>
    private IrRegister SignedDivide(IrLeaf leaf, bool remainder)
    {
        var divide = code.Fresh(DivideStem);
        var divided = code.Fresh(DividedStem);
        Operands(leaf);
        code.Op(IrOpcode.Cmp, Immediate(-1), Quad(IrRegister.Rcx));
        code.JumpWhen(IrCondition.NotEqual, new IrDestination.Point(divide));
        if (remainder)
        {
            code.Op(IrOpcode.Mov, Immediate(0), Quad(IrRegister.Rax));
        }
        else
        {
            code.Op(IrOpcode.Neg, Quad(IrRegister.Rax));
            Raise(leaf);
        }

        code.Jump(new IrDestination.Point(divided));
        code.Point(divide);
        code.Op(IrOpcode.Cqo);
        code.Op(IrOpcode.Idiv, Quad(IrRegister.Rcx));
        Remainder(remainder);
        code.Point(divided);
        return IrRegister.Rax;
    }

    /// <summary>`div` divides %rdx:%rax, so %rdx is cleared first.</summary>
    private IrRegister UnsignedDivide(IrLeaf leaf, bool remainder)
    {
        Operands(leaf);
        code.Op(IrOpcode.Mov, Immediate(0), Quad(IrRegister.Rdx));
        code.Op(IrOpcode.Div, Quad(IrRegister.Rcx));
        Remainder(remainder);
        return IrRegister.Rax;
    }

    /// <summary>A division leaves its remainder in %rdx, which a remainder moves into %rax beside where a quotient is.</summary>
    private void Remainder(bool remainder)
    {
        if (remainder)
        {
            code.Op(IrOpcode.Mov, Quad(IrRegister.Rdx), Quad(IrRegister.Rax));
        }
    }

    /// <summary>
    /// The amount in %rcx, which shifts by %cl. A left shift keeps the low bits of a narrower type and extends them
    /// back to the word, so bits shifted out are gone.
    /// </summary>
    private IrRegister Shift(IrLeaf leaf, IrOpcode opcode)
    {
        operands.Load(leaf.Right, IrRegister.Rcx);
        var into = operands.Into(leaf.Target);
        operands.Load(leaf.Left, into);
        code.Op(opcode, Named(IrRegister.Rcx, Word.ByteBits), Quad(into));
        if (opcode == IrOpcode.Shl)
        {
            Extend(leaf.At, into);
        }

        return into;
    }

    /// <summary>The low bits of <paramref name="into"/> that <paramref name="at"/> keeps, extended back to the word by its sign.</summary>
    private void Extend(IntegerFormat at, IrRegister into)
    {
        if (at.Bits >= Word.Bits)
        {
            return;
        }

        var spare = Immediate(Word.Bits - at.Bits);
        code.Op(IrOpcode.Shl, spare, Quad(into));
        var down = IrOpcode.Shr;
        if (at.Signed)
        {
            down = IrOpcode.Sar;
        }

        code.Op(down, spare, Quad(into));
    }
}
