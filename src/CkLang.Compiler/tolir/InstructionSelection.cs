using System.Numerics;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.ToLir.MachineCode;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Selects the code of the straight-line instructions of one function, once every slot has its register or its home. A
/// word that lives in a register is read and written there; any other goes through %rax, a second operand through
/// %rcx, and a place's index through %rdx, none of which a slot takes. Every check jumps to the destination of its
/// failure. A float instruction is the one SSE instruction it names at its format, over the registers and operands it
/// names.
/// </summary>
public sealed class InstructionSelection(MachineCode code, SlotOperands operands) : IIrInstructionVisitor
{
    private const string ScanStem = "scan";
    private const string FoundStem = "found";

    /// <summary>The bits that pick a bit of a byte, and the shift that takes a bit's index to its byte's.</summary>
    private const int BitOfByte = Word.ByteBits - 1;
    private static readonly int ByteShift = BitOperations.Log2(Word.ByteBits);

    /// <summary>The most bytes a copy or a zeroing moves one at a time; past them, a string instruction repeats.</summary>
    private const int UnrolledBytes = 64;

    /// <summary>The `mov` that stores an immediate of each width, which names the width itself.</summary>
    private static readonly IReadOnlyDictionary<int, IrOpcode> Stores = new Dictionary<int, IrOpcode>
    {
        [Word.Bits] = IrOpcode.Movq, [IrTarget.LongBits] = IrOpcode.Movl, [IrTarget.ShortBits] = IrOpcode.Movw, [Word.ByteBits] = IrOpcode.Movb,
    };

    /// <summary>The string move of each width, which copies from (%rsi) to (%rdi) and steps both past what it copied.</summary>
    private static readonly IReadOnlyDictionary<int, IrOpcode> StringMoves = new Dictionary<int, IrOpcode>
    {
        [Word.Bits] = IrOpcode.Movsq, [IrTarget.LongBits] = IrOpcode.Movsl, [IrTarget.ShortBits] = IrOpcode.Movsw, [Word.ByteBits] = IrOpcode.Movsb,
    };

    /// <summary>The string store of each width, which writes %rax's low bytes to (%rdi) and steps it past what it wrote.</summary>
    private static readonly IReadOnlyDictionary<int, IrOpcode> StringStores = new Dictionary<int, IrOpcode>
    {
        [Word.Bits] = IrOpcode.Stosq, [IrTarget.LongBits] = IrOpcode.Stosl, [IrTarget.ShortBits] = IrOpcode.Stosw, [Word.ByteBits] = IrOpcode.Stosb,
    };

    private readonly LeafSelection _leaves = new(code, operands);

    private static readonly IrMachineOperand Rax = Quad(IrRegister.Rax);
    private static readonly IrMachineOperand Rcx = Quad(IrRegister.Rcx);
    private static readonly IrMachineOperand Rdx = Quad(IrRegister.Rdx);
    private static readonly IrMachineOperand Rsi = Quad(IrRegister.Rsi);
    private static readonly IrMachineOperand Rdi = Quad(IrRegister.Rdi);
    private static readonly IrMachineOperand Eax = Named(IrRegister.Rax, IrTarget.LongBits);
    private static readonly IrMachineOperand Ecx = Named(IrRegister.Rcx, IrTarget.LongBits);

    /// <summary>
    /// A target that lives in a register is loaded straight from the word; one at its home is stored as
    /// <see cref="SlotOperands.Store"/> stores a word.
    /// </summary>
    public void VisitStore(IrStore store)
    {
        if (operands.Register(store.Target) is { } register)
        {
            operands.Load(store.Value, register);
            return;
        }

        operands.Store(store.Value, operands.Slot(store.Target));
    }

    public void VisitLeaf(IrLeaf leaf) => _leaves.Select(leaf);

    /// <summary>
    /// The word tested against 0 when it must not be 0, then compared with each bound it has, by the signed conditions
    /// for a signed word and the unsigned ones else. A word in memory is compared there; a constant goes through %rax,
    /// and a bound past 32 bits through %rcx.
    /// </summary>
    public void VisitCheckFits(IrCheckFits check)
    {
        var value = Checked(check.Value);
        if (check.NonZero)
        {
            ZeroTest(check.Value, value);
            code.JumpWhen(IrCondition.Equal, check.Fails);
        }

        if (check.Min is { } min)
        {
            code.Op(IrOpcode.Cmpq, operands.Operand(min, IrRegister.Rcx), value);
            code.JumpWhen(Order(check.Signed, IrCondition.Less, IrCondition.Below), check.Fails);
        }

        if (check.Max is { } max)
        {
            code.Op(IrOpcode.Cmpq, operands.Operand(max, IrRegister.Rcx), value);
            code.JumpWhen(Order(check.Signed, IrCondition.Greater, IrCondition.Above), check.Fails);
        }
    }

    /// <summary>The operand a check compares: a constant in %rax, any other word where it is, or a narrower scalar through %rax.</summary>
    private IrMachineOperand Checked(IrOperand word)
    {
        if (SlotOperands.ImmediateOf(word) is null)
        {
            return operands.Operand(word, IrRegister.Rax);
        }

        return Quad(operands.InRegister(word, IrRegister.Rax));
    }

    /// <summary>A word in a register tests itself against 0; one in memory is compared with an immediate 0.</summary>
    private void ZeroTest(IrOperand word, IrMachineOperand value)
    {
        if (value == Rax || operands.Register(word) is not null)
        {
            code.Op(IrOpcode.Test, value, value);
            return;
        }

        code.Op(IrOpcode.Cmpq, Immediate(0), value);
    }

    /// <summary>The condition of a signed word, <paramref name="signed"/>, or of an unsigned one, <paramref name="unsigned"/>.</summary>
    private static IrCondition Order(bool isSigned, IrCondition signed, IrCondition unsigned)
    {
        if (isSigned)
        {
            return signed;
        }

        return unsigned;
    }

    /// <summary>A target that lives in a register is loaded straight into it; one in memory through %rax.</summary>
    public void VisitLoad(IrLoad load)
    {
        var into = operands.Into(load.Target);
        operands.Load(load.From.Scalar, operands.Place(load.From), into);
        operands.Settle(into, load.Target);
    }

    /// <summary>A constant that fits 32 bits is stored as an immediate; any other word from its register, or through %rax.</summary>
    public void VisitPut(IrPut put)
    {
        var bits = put.Target.Scalar.Bits;
        if (SlotOperands.ImmediateOf(put.Value) is { } immediate)
        {
            code.Op(Stores[bits], immediate, operands.Place(put.Target));
            return;
        }

        var source = operands.InRegister(put.Value, IrRegister.Rax);
        code.Op(IrOpcode.Mov, Named(source, bits), operands.Place(put.Target));
    }

    /// <summary>
    /// A copy up to <see cref="UnrolledBytes"/> moves its whole size through %rax, the source's address in %rcx and the
    /// destination's in %rdx: 8 at a time, and a tail of 4, 2 and 1 as the size needs. A larger copy is a string move
    /// from %rsi to %rdi: `rep movsq` and the tail of a fixed size. No slot lives in %rcx, %rsi or %rdi, and the
    /// direction flag is clear, as the System V ABI keeps it.
    /// </summary>
    public void VisitCopy(IrCopy copy)
    {
        if (copy.Size <= UnrolledBytes)
        {
            code.Op(IrOpcode.Lea, operands.Memory(copy.From), Rcx);
            code.Op(IrOpcode.Lea, operands.Memory(copy.To), Rdx);
            foreach (var (offset, bits) in Runs(copy.Size))
            {
                var scratch = Named(IrRegister.Rax, bits);
                code.Op(IrOpcode.Mov, At(offset, IrRegister.Rcx), scratch);
                code.Op(IrOpcode.Mov, scratch, At(offset, IrRegister.Rdx));
            }

            return;
        }

        // Each address may go through %rsi or %rdx, so the source is in %rax before either is set.
        code.Op(IrOpcode.Lea, operands.Memory(copy.From), Rax);
        code.Op(IrOpcode.Lea, operands.Memory(copy.To), Rdi);
        code.Op(IrOpcode.Mov, Rax, Rsi);
        code.Op(IrOpcode.Mov, Immediate(copy.Size / Word.Bytes), Rcx);
        code.Op(IrOpcode.RepMovsq);
        foreach (var (_, bits) in Runs(copy.Size % Word.Bytes))
        {
            code.Op(StringMoves[bits]);
        }
    }

    /// <summary>
    /// A zeroing up to <see cref="UnrolledBytes"/> stores immediate zeroes through the address in %rdx, widest first. A
    /// larger one is `rep stosq` of %rax, zeroed, to %rdi, the count moved into %rcx before %rax is zeroed, and the tail
    /// of `stosl`, `stosw` and `stosb`.
    /// </summary>
    public void VisitZero(IrZero zero)
    {
        if (zero.Size <= UnrolledBytes)
        {
            code.Op(IrOpcode.Lea, operands.Memory(zero.To), Rdx);
            foreach (var (offset, bits) in Runs(zero.Size))
            {
                code.Op(Stores[bits], Immediate(0), At(offset, IrRegister.Rdx));
            }

            return;
        }

        code.Op(IrOpcode.Lea, operands.Memory(zero.To), Rdi);
        code.Op(IrOpcode.Mov, Immediate(zero.Size / Word.Bytes), Rcx);
        code.Op(IrOpcode.Xor, Eax, Eax);
        code.Op(IrOpcode.RepStosq);
        foreach (var (_, bits) in Runs(zero.Size % Word.Bytes))
        {
            code.Op(StringStores[bits]);
        }
    }

    /// <summary>Each move of <paramref name="size"/> bytes, widest first, by its offset and its width in bits.</summary>
    private static IReadOnlyList<(int Offset, int Bits)> Runs(int size)
    {
        var runs = new List<(int Offset, int Bits)>();
        var offset = 0;
        foreach (var bits in IrTarget.Widths)
        {
            var bytes = bits / Word.ByteBits;
            while (size - offset >= bytes)
            {
                runs.Add((offset, bits));
                offset += bytes;
            }
        }

        return runs;
    }

    /// <summary>The index, compared unsigned with the capacity, raises at or past it.</summary>
    public void VisitCheckBound(IrCheckBound check)
    {
        code.Op(IrOpcode.Cmp, Immediate(check.Capacity), Quad(operands.InRegister(check.Index, IrRegister.Rax)));
        code.JumpWhen(IrCondition.AboveOrEqual, check.Fails);
    }

    /// <summary>
    /// A constant bit is one `or` or `and` of an immediate into its byte. Any other bit's byte address goes into %rdx, its
    /// index in the byte into %cl, and a byte with that one bit, or every other, from %eax is or'd or and'd into it.
    /// </summary>
    public void VisitMark(IrMark mark)
    {
        if (mark.Bit is IrOperand.Constant constant)
        {
            MarkConstant(mark.Bits, constant.Bits, mark.Filled);
            return;
        }

        ByteOfBit(mark.Bits, mark.Bit);
        code.Op(IrOpcode.Mov, Immediate(1), Eax);
        code.Op(IrOpcode.Shl, Named(IrRegister.Rcx, Word.ByteBits), Eax);
        if (!mark.Filled)
        {
            code.Op(IrOpcode.Not, Eax);
            code.Op(IrOpcode.And, Named(IrRegister.Rax, Word.ByteBits), At(0, IrRegister.Rdx));
            return;
        }

        code.Op(IrOpcode.Or, Named(IrRegister.Rax, Word.ByteBits), At(0, IrRegister.Rdx));
    }

    /// <summary>Constant bit <paramref name="bit"/> of the bits at <paramref name="bits"/> set by an `or` of it into its byte, or cleared by an `and` of every other.</summary>
    private void MarkConstant(IrLocation bits, long bit, bool filled)
    {
        var memory = operands.Memory(bits with { Offset = bits.Offset + (int)(bit >> ByteShift) });
        var mask = 1 << (int)(bit & BitOfByte);
        if (filled)
        {
            code.Op(IrOpcode.Orb, Immediate(mask), memory);
            return;
        }

        code.Op(IrOpcode.Andb, Immediate((sbyte)~mask), memory);
    }

    /// <summary>The byte that holds the bit is loaded, shifted down by the bit's index in it, and the low bit kept.</summary>
    public void VisitTestBit(IrTestBit test)
    {
        ByteOfBit(test.Bits, test.Bit);
        var into = Quad(operands.Into(test.Target));
        code.Op(IrOpcode.Movzbq, At(0, IrRegister.Rdx), into);
        code.Op(IrOpcode.Shr, Named(IrRegister.Rcx, Word.ByteBits), into);
        code.Op(IrOpcode.And, Immediate(1), into);
        operands.Settle(into.Name, test.Target);
    }

    /// <summary>
    /// The address of the byte that holds bit <paramref name="bit"/>, a word, of the bits at <paramref name="bits"/> in
    /// %rdx, and the bit's index in that byte in %cl. The word is read before %rax is written.
    /// </summary>
    private void ByteOfBit(IrLocation bits, IrOperand bit)
    {
        var index = Quad(operands.InRegister(bit, IrRegister.Rax));
        code.Op(IrOpcode.Lea, operands.Memory(bits), Rdx);
        code.Op(IrOpcode.Mov, index, Rcx);
        code.Op(IrOpcode.Shr, Immediate(ByteShift), Rcx);
        code.Op(IrOpcode.Add, Rcx, Rdx);
        code.Op(IrOpcode.Mov, index, Rcx);
        code.Op(IrOpcode.And, Immediate(BitOfByte), Ecx);
    }

    /// <summary>
    /// The bits are scanned from their address in %rdx, the bits passed counted in %rcx: a word at a time, inverted, so
    /// `tzcnt` counts the set bits below the first clear one, and the scan stops at the first word that has one. The
    /// bytes past the last whole word go 4, 2 and 1 at a time, each loaded zero-extended, so a chunk whose bits are all
    /// set counts its width. The last chunk needs no test: its count is the answer. The answer is the count plus the
    /// bits passed, in %rax.
    /// </summary>
    public void VisitFirstClear(IrFirstClear first)
    {
        var found = new IrDestination.Point(code.Fresh(FoundStem));
        code.Op(IrOpcode.Lea, operands.Memory(first.Bits), Rdx);
        code.Op(IrOpcode.Xor, Ecx, Ecx);
        code.Op(IrOpcode.Xor, Eax, Eax);
        var words = first.Bytes / Word.Bytes;
        if (words > 0)
        {
            var scan = code.Fresh(ScanStem);
            code.Point(scan);
            Inverted(Word.Bits, 0);
            code.Op(IrOpcode.Cmp, Immediate(Word.Bits), Rax);
            code.JumpWhen(IrCondition.Below, found);
            code.Op(IrOpcode.Add, Immediate(Word.Bytes), Rdx);
            code.Op(IrOpcode.Add, Immediate(Word.Bits), Rcx);
            code.Op(IrOpcode.Cmp, Immediate(words * Word.Bits), Rcx);
            code.JumpWhen(IrCondition.Below, new IrDestination.Point(scan));
            code.Op(IrOpcode.Xor, Eax, Eax);
        }

        var chunks = Runs(first.Bytes % Word.Bytes);
        foreach (var (offset, bits) in chunks)
        {
            Inverted(bits, offset);
            if ((offset, bits) != chunks[^1])
            {
                code.Op(IrOpcode.Cmp, Immediate(bits), Rax);
                code.JumpWhen(IrCondition.Below, found);
                code.Op(IrOpcode.Add, Immediate(bits), Rcx);
            }
        }

        code.Point(found.Label);
        code.Op(IrOpcode.Add, Rcx, Rax);
        operands.Settle(IrRegister.Rax, first.Target);
    }

    /// <summary>
    /// The <paramref name="bits"/> at <paramref name="offset"/> from %rdx loaded zero-extended into %rax and inverted, then
    /// the count of their trailing zeroes, the set bits below the first clear one, in %rax: 64 when every bit of the word
    /// is set.
    /// </summary>
    private void Inverted(int bits, int offset)
    {
        operands.Load(new IntegerFormat(bits, Signed: false), At(offset, IrRegister.Rdx), IrRegister.Rax);
        code.Op(IrOpcode.Not, Rax);
        code.Op(IrOpcode.Tzcnt, Rax, Rax);
    }

    public void VisitFloatLoad(IrFloatLoad load) => code.Op(FloatOpcodes.Of(load.Format).Move, operands.Float(load.From), Quad(load.Into));

    public void VisitFloatStore(IrFloatStore store) => code.Op(FloatOpcodes.Of(store.Format).Move, Quad(store.From), operands.Slot(store.Target));

    public void VisitFloatPut(IrFloatPut put) => code.Op(FloatOpcodes.Of(put.Format).Move, Quad(put.From), operands.Place(put.Target));

    public void VisitFloatPass(IrFloatPass pass) => code.Op(FloatOpcodes.Of(pass.Format).Move, Quad(pass.From), At(pass.Offset, IrRegister.Rsp));

    public void VisitFloatLeaf(IrFloatLeaf leaf) =>
        code.Op(FloatOpcodes.Of(leaf.Format).Operations[leaf.Operation], operands.Float(leaf.Right), Quad(leaf.Into));

    public void VisitFloatNegate(IrFloatNegate negate) => code.Op(FloatOpcodes.Of(negate.Format).Negate, Quad(negate.Sign), Quad(negate.Into));

    public void VisitFloatConvert(IrFloatConvert convert) =>
        code.Op(FloatOpcodes.Of(convert.Format).FromWord, operands.Slot(convert.Word), Quad(convert.Into));

    /// <summary>
    /// The float's bits go into the register of their width that the target lives in, or %rax, which clears the word's
    /// bits above them, and from there into the target.
    /// </summary>
    public void VisitFloatBits(IrFloatBits bits)
    {
        var into = operands.Into(bits.Target);
        code.Op(FloatOpcodes.Of(bits.Format).Bits, Quad(bits.From), Named(into, bits.Format.Bits));
        operands.Settle(into, bits.Target);
    }

    public void VisitFloatWiden(IrFloatWiden widen) => code.Op(IrOpcode.Cvtss2sd, operands.Float(widen.From), Quad(widen.Into));

    /// <summary>The square root is `sqrtss` or `sqrtsd`; a rounding is `roundss` or `roundsd` with the immediate of its mode.</summary>
    public void VisitFloatUnary(IrFloatUnary unary)
    {
        var opcodes = FloatOpcodes.Of(unary.Format);
        var register = Quad(unary.Into);
        if (unary.Operation == IrFloatUnaryOperation.SquareRoot)
        {
            code.Op(opcodes.SquareRoot, register, register);
            return;
        }

        code.Op(opcodes.Round, Immediate(FloatOpcodes.Mode(unary.Operation)), register, register);
    }

    public void VisitFloatCombine(IrFloatCombine combine) =>
        code.Op(FloatOpcodes.Of(combine.Format).Operations[combine.Operation], Quad(combine.Right), Quad(combine.Into));

    /// <summary>
    /// `ucomiss` or `ucomisd` sets the carry when the float lies below the constant or either is a NaN, unordered, so
    /// one `jb` after the compare with the least catches both; past it, a `jae` after the compare with the bound
    /// catches a float at or above it.
    /// </summary>
    public void VisitFloatCheckRange(IrFloatCheckRange check)
    {
        var compare = FloatOpcodes.Of(check.Format).Compare;
        var value = Quad(check.Value);
        code.Op(compare, operands.Float(check.Least), value);
        code.JumpWhen(IrCondition.Below, check.Fails);
        code.Op(compare, operands.Float(check.Below), value);
        code.JumpWhen(IrCondition.AboveOrEqual, check.Fails);
    }

    /// <summary>The word goes into the register the target lives in, or %rax, and from there into the target.</summary>
    public void VisitFloatToWord(IrFloatToWord convert)
    {
        var into = operands.Into(convert.Target);
        code.Op(FloatOpcodes.Of(convert.Format).ToWord, Quad(convert.From), Quad(into));
        operands.Settle(into, convert.Target);
    }

    /// <summary>The address is computed in the register the target lives in, or in %rax.</summary>
    public void VisitAddress(IrAddress address)
    {
        var into = operands.Into(address.Target);
        code.Op(IrOpcode.Lea, operands.Memory(address.Of), Quad(into));
        operands.Settle(into, address.Target);
    }

    /// <summary>The address of the static object is computed from %rip, in the register the target lives in or in %rax.</summary>
    public void VisitStaticAddress(IrStaticAddress address)
    {
        var into = operands.Into(address.Target);
        code.Op(IrOpcode.Lea, new IrMachineOperand.Static(address.Symbol), Quad(into));
        operands.Settle(into, address.Target);
    }
}
