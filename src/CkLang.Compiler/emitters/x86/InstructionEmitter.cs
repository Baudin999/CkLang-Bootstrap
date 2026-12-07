using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits the straight-line instructions of one function. A word that lives in a register is read and written there; any
/// other goes through %rax, a second operand through %rcx, and a place's index through %rdx. Every check jumps to the
/// stub of its raise, or to where <paramref name="destination"/> says a jump to the block that answers its failure
/// goes. A float instruction of LIR is the one SSE instruction it names at its format, over the registers and operands
/// it names.
/// </summary>
public sealed class InstructionEmitter(EmitTarget target, Func<string, string> newLabel, Func<IrLabel, string> destination)
    : IIrInstructionVisitor
{
    private const string ScanStem = "scan";
    private const string FoundStem = "found";

    /// <summary>The bits that pick a bit of a byte, and the shift that takes a bit's index to its byte's.</summary>
    private const int BitOfByte = Registers.ByteBits - 1;
    private const int ByteShift = 3;

    /// <summary>
    /// The largest fixed copy moved through a register. Up to 64 bytes the moves are at most 16 instructions and a tail
    /// of 6, which run faster than a string move starts; past it they grow by 2 instructions for each 8 bytes, while a
    /// string move stays 5 and runs as fast as the moves.
    /// </summary>
    private const int UnrolledCopyBytes = 64;

    /// <summary>The string move of each width.</summary>
    private static readonly IReadOnlyDictionary<int, string> StringMoves = new Dictionary<int, string>
    {
        [Registers.QuadBits] = Movsq, [Registers.LongBits] = Movsl, [Registers.WordBits] = Movsw, [Registers.ByteBits] = Movsb,
    };

    /// <summary>The string store of each width.</summary>
    private static readonly IReadOnlyDictionary<int, string> StringStores = new Dictionary<int, string>
    {
        [Registers.QuadBits] = Stosq, [Registers.LongBits] = Stosl, [Registers.WordBits] = Stosw, [Registers.ByteBits] = Stosb,
    };

    private const int QuadBytes = Registers.QuadBits / Registers.ByteBits;

    private readonly LeafEmitter _leaves = new(target, newLabel, destination);

    /// <summary>
    /// A target that lives in a register is loaded straight from the word; one at its home is stored as
    /// <see cref="EmitTarget.Store"/> stores a word.
    /// </summary>
    public void VisitStore(IrStore store)
    {
        if (target.Register(store.Target) is { } register)
        {
            target.Load(store.Value, register);
            return;
        }

        target.Store(store.Value, target.Slot(store.Target));
    }

    public void VisitLeaf(IrLeaf leaf) => _leaves.Emit(leaf);

    /// <summary>
    /// The word tested against 0 when it must not be 0, then compared with each bound it has, by the signed conditions
    /// for a signed word and the unsigned ones else. A word in memory is compared there; a constant goes through %rax,
    /// and a bound past 32 bits through %rcx.
    /// </summary>
    public void VisitCheckFits(IrCheckFits check)
    {
        var raise = check.Answers is { } answers ? destination(answers) : X86Emitter.RaiseSymbol(check.Kind);
        var value = EmitTarget.Immediate(check.Value) is null ? target.Operand(check.Value, Rax) : target.InRegister(check.Value, Rax);
        if (check.NonZero)
        {
            if (value == Rax || target.Register(check.Value) is not null)
            {
                target.Writer.Op(Test, value, value);
            }
            else
            {
                target.Writer.Op(Cmpq, AsmWriter.Immediate(0), value);
            }

            target.Writer.Op(Je, raise);
        }

        if (check.Min is { } min)
        {
            target.Writer.Op(Cmpq, target.Operand(min, Rcx), value);
            target.Writer.Op(check.Signed ? Jl : Jb, raise);
        }

        if (check.Max is { } max)
        {
            target.Writer.Op(Cmpq, target.Operand(max, Rcx), value);
            target.Writer.Op(check.Signed ? Jg : Ja, raise);
        }
    }

    /// <summary>A target that lives in a register is loaded straight into it; one in memory through %rax.</summary>
    public void VisitLoad(IrLoad load)
    {
        var into = target.Into(load.Target);
        Registers.Load(target.Writer, load.From.Scalar, target.Place(load.From), into);
        target.Settle(into, load.Target);
    }

    /// <summary>A constant that fits 32 bits is stored as an immediate; any other word from its register, or through %rax.</summary>
    public void VisitPut(IrPut put)
    {
        var bits = put.Target.Scalar.Bits;
        if (EmitTarget.Immediate(put.Value) is { } immediate)
        {
            target.Writer.Op(Registers.Store(bits), immediate, target.Place(put.Target));
            return;
        }

        var source = target.InRegister(put.Value, Rax);
        target.Writer.Op(Mov, Registers.Named(source, bits), target.Place(put.Target));
    }

    /// <summary>
    /// A copy up to <see cref="UnrolledCopyBytes"/> moves its whole size through %rax, the source's address in %rcx and
    /// the destination's in %rdx: 8 at a time, and a tail of 4, 2 and 1 as the size needs. A larger copy is a string
    /// move from %rsi to %rdi: `rep movsq` and the tail of a fixed size. No slot lives in %rcx, %rsi or %rdi, and the
    /// direction flag is clear, as the System V ABI keeps it.
    /// </summary>
    public void VisitCopy(IrCopy copy)
    {
        if (copy.Size <= UnrolledCopyBytes)
        {
            target.Writer.Op(Lea, target.Memory(copy.From), Rcx);
            target.Writer.Op(Lea, target.Memory(copy.To), Rdx);
            Moves(copy.Size, (offset, bits) =>
            {
                var scratch = Registers.Named(Rax, bits);
                target.Writer.Op(Mov, AsmWriter.Memory(offset, Rcx), scratch);
                target.Writer.Op(Mov, scratch, AsmWriter.Memory(offset, Rdx));
            });
            return;
        }

        // Each address may go through %rsi or %rdx, so the source is in %rax before either is set.
        target.Writer.Op(Lea, target.Memory(copy.From), Rax);
        target.Writer.Op(Lea, target.Memory(copy.To), Rdi);
        target.Writer.Op(Mov, Rax, Rsi);
        target.Writer.Op(Mov, AsmWriter.Immediate(copy.Size / QuadBytes), Rcx);
        target.Writer.Op(Rep, Movsq);
        Moves(copy.Size % QuadBytes, (_, bits) => target.Writer.Op(StringMoves[bits]));
    }

    /// <summary>
    /// A zeroing up to <see cref="UnrolledCopyBytes"/> stores immediate zeroes through the address in %rdx, widest first.
    /// A larger one is `rep stosq` of %rax, zeroed, to %rdi and the tail of `stosl`, `stosw` and `stosb`.
    /// </summary>
    public void VisitZero(IrZero zero)
    {
        if (zero.Size <= UnrolledCopyBytes)
        {
            target.Writer.Op(Lea, target.Memory(zero.To), Rdx);
            Moves(zero.Size, (offset, bits) => target.Writer.Op(Registers.Store(bits), AsmWriter.Immediate(0), AsmWriter.Memory(offset, Rdx)));
            return;
        }

        target.Writer.Op(Lea, target.Memory(zero.To), Rdi);
        StringZero(AsmWriter.Immediate(zero.Size / QuadBytes), Registers.QuadBits);
        Moves(zero.Size % QuadBytes, (_, bits) => target.Writer.Op(StringStores[bits]));
    }

    /// <summary>`rep stos` of <paramref name="count"/> zeroes of <paramref name="bits"/> each to %rdi, the count moved into %rcx before %rax is zeroed.</summary>
    private void StringZero(string count, int bits)
    {
        target.Writer.Op(Mov, count, Rcx);
        target.Writer.Op(Xor, Eax, Eax);
        target.Writer.Op(Rep, StringStores[bits]);
    }

    /// <summary>Hands <paramref name="move"/> each move of <paramref name="size"/> bytes, widest first, by its offset and its width in bits.</summary>
    private static void Moves(int size, Action<int, int> move)
    {
        var offset = 0;
        foreach (var bits in Registers.Widths)
        {
            var bytes = bits / Registers.ByteBits;
            for (; size - offset >= bytes; offset += bytes)
            {
                move(offset, bits);
            }
        }
    }

    /// <summary>The index, compared unsigned with the capacity, raises at or past it.</summary>
    public void VisitCheckBound(IrCheckBound check)
    {
        target.Writer.Op(Cmp, AsmWriter.Immediate(check.Capacity), target.InRegister(check.Index, Rax));
        target.Writer.Op(Jae, X86Emitter.RaiseSymbol(check.Kind));
    }

    /// <summary>
    /// A constant bit is one `or` or `and` of an immediate into its byte. Any other bit's byte address goes into %rdx, its
    /// index in the byte into %cl, and a byte with that one bit, or every other, from %eax is or'd or and'd into it.
    /// </summary>
    public void VisitMark(IrMark mark)
    {
        if (mark.Bit is IrOperand.Constant constant)
        {
            var (memory, bit) = ConstantBit(mark.Bits, constant.Bits);
            target.Writer.Op(mark.Filled ? Orb : Andb, AsmWriter.Immediate(mark.Filled ? 1 << bit : (sbyte)~(1 << bit)), memory);
            return;
        }

        ByteOfBit(mark.Bits, mark.Bit);
        target.Writer.Op(Mov, AsmWriter.Immediate(1), Eax);
        target.Writer.Op(Shl, Cl, Eax);
        if (!mark.Filled)
        {
            target.Writer.Op(Not, Eax);
        }

        target.Writer.Op(mark.Filled ? Or : And, Al, AsmWriter.Memory(0, Rdx));
    }

    /// <summary>The byte that holds the bit is loaded, shifted down by the bit's index in it, and the low bit kept.</summary>
    public void VisitTestBit(IrTestBit test)
    {
        ByteOfBit(test.Bits, test.Bit);
        var into = target.Into(test.Target);
        target.Writer.Op(Movzbq, AsmWriter.Memory(0, Rdx), into);
        target.Writer.Op(Shr, Cl, into);
        target.Writer.Op(And, AsmWriter.Immediate(1), into);
        target.Settle(into, test.Target);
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
        var found = newLabel(FoundStem);
        target.Writer.Op(Lea, target.Memory(first.Bits), Rdx);
        target.Writer.Op(Xor, Ecx, Ecx);
        target.Writer.Op(Xor, Eax, Eax);
        var words = first.Bytes / QuadBytes;
        if (words > 0)
        {
            var scan = newLabel(ScanStem);
            target.Writer.Label(scan);
            Inverted(Registers.QuadBits, 0);
            target.Writer.Op(Cmp, AsmWriter.Immediate(Registers.QuadBits), Rax);
            target.Writer.Op(Jb, found);
            target.Writer.Op(X86Names.Add, AsmWriter.Immediate(QuadBytes), Rdx);
            target.Writer.Op(X86Names.Add, AsmWriter.Immediate(Registers.QuadBits), Rcx);
            target.Writer.Op(Cmp, AsmWriter.Immediate(words * Registers.QuadBits), Rcx);
            target.Writer.Op(Jb, scan);
            target.Writer.Op(Xor, Eax, Eax);
        }

        var chunks = new List<(int Offset, int Bits)>();
        Moves(first.Bytes % QuadBytes, (offset, bits) => chunks.Add((offset, bits)));
        foreach (var (offset, bits) in chunks)
        {
            Inverted(bits, offset);
            if ((offset, bits) != chunks[^1])
            {
                target.Writer.Op(Cmp, AsmWriter.Immediate(bits), Rax);
                target.Writer.Op(Jb, found);
                target.Writer.Op(X86Names.Add, AsmWriter.Immediate(bits), Rcx);
            }
        }

        target.Writer.Label(found);
        target.Writer.Op(X86Names.Add, Rcx, Rax);
        target.Settle(Rax, first.Target);
    }

    /// <summary>
    /// The <paramref name="bits"/> at <paramref name="offset"/> from %rdx loaded zero-extended into %rax and inverted, then
    /// the count of their trailing zeroes, the set bits below the first clear one, in %rax: 64 when every bit of the word
    /// is set.
    /// </summary>
    private void Inverted(int bits, int offset)
    {
        Registers.Load(target.Writer, new IntegerFormat(bits, Signed: false), AsmWriter.Memory(offset, Rdx), Rax);
        target.Writer.Op(Not, Rax);
        target.Writer.Op(Tzcnt, Rax, Rax);
    }

    /// <summary>The memory of the byte that holds constant bit <paramref name="bit"/> of the bits at <paramref name="bits"/>, and its index in that byte.</summary>
    private (string Memory, int Bit) ConstantBit(IrLocation bits, long bit) =>
        (target.Memory(bits with { Offset = bits.Offset + (int)(bit >> ByteShift) }), (int)(bit & BitOfByte));

    /// <summary>
    /// The address of the byte that holds bit <paramref name="bit"/>, a word, of the bits at <paramref name="bits"/> in
    /// %rdx, and the bit's index in that byte in %cl. The word is read before %rax is written.
    /// </summary>
    private void ByteOfBit(IrLocation bits, IrOperand bit)
    {
        var index = target.InRegister(bit, Rax);
        target.Writer.Op(Lea, target.Memory(bits), Rdx);
        target.Writer.Op(Mov, index, Rcx);
        target.Writer.Op(Shr, AsmWriter.Immediate(ByteShift), Rcx);
        target.Writer.Op(X86Names.Add, Rcx, Rdx);
        target.Writer.Op(Mov, index, Rcx);
        target.Writer.Op(And, AsmWriter.Immediate(BitOfByte), Ecx);
    }

    public void VisitFloatLoad(IrFloatLoad load) =>
        target.Writer.Op(FloatInstructions.Of(load.Format).Move, target.Float(load.From), Registers.Float(load.Into));

    public void VisitFloatStore(IrFloatStore store) =>
        target.Writer.Op(FloatInstructions.Of(store.Format).Move, Registers.Float(store.From), target.Slot(store.Target));

    public void VisitFloatPut(IrFloatPut put) => target.Writer.Op(FloatInstructions.Of(put.Format).Move, Registers.Float(put.From), target.Place(put.Target));

    public void VisitFloatPass(IrFloatPass pass) =>
        target.Writer.Op(FloatInstructions.Of(pass.Format).Move, Registers.Float(pass.From), AsmWriter.Memory(pass.Offset, Rsp));

    public void VisitFloatLeaf(IrFloatLeaf leaf) =>
        target.Writer.Op(FloatInstructions.Of(leaf.Format).Operations[leaf.Operation], target.Float(leaf.Right), Registers.Float(leaf.Into));

    public void VisitFloatNegate(IrFloatNegate negate) =>
        target.Writer.Op(FloatInstructions.Of(negate.Format).Negate, Registers.Float(negate.Sign), Registers.Float(negate.Into));

    public void VisitFloatConvert(IrFloatConvert convert) =>
        target.Writer.Op(FloatInstructions.Of(convert.Format).FromWord, target.Slot(convert.Word), Registers.Float(convert.Into));

    /// <summary>
    /// The float's bits go into the register of their width that the target lives in, or %rax, which clears the word's
    /// bits above them, and from there into the target.
    /// </summary>
    public void VisitFloatBits(IrFloatBits bits)
    {
        var into = target.Into(bits.Target);
        target.Writer.Op(FloatInstructions.Of(bits.Format).Bits, Registers.Float(bits.From), Registers.Named(into, bits.Format.Bits));
        target.Settle(into, bits.Target);
    }

    public void VisitFloatWiden(IrFloatWiden widen) => target.Writer.Op(Cvtss2sd, target.Float(widen.From), Registers.Float(widen.Into));

    /// <summary>The square root is `sqrtss` or `sqrtsd`; a rounding is `roundss` or `roundsd` with the immediate of its mode.</summary>
    public void VisitFloatUnary(IrFloatUnary unary)
    {
        var instructions = FloatInstructions.Of(unary.Format);
        var register = Registers.Float(unary.Into);
        if (unary.Operation == IrFloatUnaryOperation.SquareRoot)
        {
            target.Writer.Op(instructions.SquareRoot, register, register);
            return;
        }

        var mode = FloatInstructions.Mode(unary.Operation);
        target.Writer.Op(instructions.Round, AsmWriter.Immediate(mode), register, register);
    }

    public void VisitFloatCombine(IrFloatCombine combine) =>
        target.Writer.Op(FloatInstructions.Of(combine.Format).Operations[combine.Operation], Registers.Float(combine.Right), Registers.Float(combine.Into));

    /// <summary>
    /// `ucomiss` or `ucomisd` sets the carry when the float lies below the constant or either is a NaN, unordered, so
    /// one `jb` after the compare with the least catches both; past it, a `jae` after the compare with the bound
    /// catches a float at or above it.
    /// </summary>
    public void VisitFloatCheckRange(IrFloatCheckRange check)
    {
        var raise = check.Answers is { } answers ? destination(answers) : X86Emitter.RaiseSymbol(check.Kind);
        var compare = FloatInstructions.Of(check.Format).Compare;
        var value = Registers.Float(check.Value);
        target.Writer.Op(compare, target.Float(check.Least), value);
        target.Writer.Op(Jb, raise);
        target.Writer.Op(compare, target.Float(check.Below), value);
        target.Writer.Op(Jae, raise);
    }

    /// <summary>The word goes into the register the target lives in, or %rax, and from there into the target.</summary>
    public void VisitFloatToWord(IrFloatToWord convert)
    {
        var into = target.Into(convert.Target);
        target.Writer.Op(FloatInstructions.Of(convert.Format).ToWord, Registers.Float(convert.From), into);
        target.Settle(into, convert.Target);
    }

    /// <summary>The address is computed in the register the target lives in, or in %rax.</summary>
    public void VisitAddress(IrAddress address)
    {
        var into = target.Into(address.Target);
        target.Writer.Op(Lea, target.Memory(address.Of), into);
        target.Settle(into, address.Target);
    }

    /// <summary>The address of the static object is computed from %rip, in the register the target lives in or in %rax.</summary>
    public void VisitStaticAddress(IrStaticAddress address)
    {
        var into = target.Into(address.Target);
        target.Writer.Op(Lea, $"{address.Symbol}({Rip})", into);
        target.Settle(into, address.Target);
    }
}
