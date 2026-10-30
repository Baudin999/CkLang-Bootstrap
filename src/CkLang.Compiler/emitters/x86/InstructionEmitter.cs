using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits the straight-line instructions of one function. A word that lives in a register is read and written there;
/// any other goes through %rax, a second operand through %rcx, and a place's index through %rdx. Every check jumps to the
/// stub of its raise. A float instruction of LIR is the one SSE instruction it names at its format, over the registers
/// and operands it names.
/// </summary>
public sealed class InstructionEmitter(EmitTarget target, Func<string, string> newLabel)
    : IIrInstructionVisitor
{
    private const string CoveredStem = "covered";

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

    private readonly LeafEmitter _leaves = new(target, newLabel);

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
        var raise = X86Emitter.RaiseSymbol(check.Kind);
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
    /// the destination's in %rdx: 8 at a time, and a tail of 4, 2 and 1 as the size needs. A list copies its whole size
    /// too, which gives the same bytes as its count, since every list holds zero past its live length, without the start
    /// of two string moves. A larger copy is a string move from %rsi to %rdi: `rep movsq` and the tail of a fixed size, and `rep movsb` of
    /// a size counted into %rcx, then zeroes over the rest of the size, its count kept in %rax, as
    /// <see cref="StringZero"/> stores them. A list of 100000 slots holding 3 moves 3. No slot lives in %rcx, %rsi or
    /// %rdi, and the direction flag is clear, as the System V ABI keeps it.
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

        // Each address may go through %rsi or %rdx, so the count is in %rcx and the source in %rax before either is set.
        if (copy.Count is { } count)
        {
            Registers.Load(target.Writer, count.Scalar, target.Place(count), Rcx);
            target.Writer.Op(Imul, AsmWriter.Immediate(copy.Stride), Rcx, Rcx);
            target.Writer.Op(X86Names.Add, AsmWriter.Immediate(copy.Head), Rcx);
        }
        target.Writer.Op(Lea, target.Memory(copy.From), Rax);
        target.Writer.Op(Lea, target.Memory(copy.To), Rdi);
        target.Writer.Op(Mov, Rax, Rsi);
        if (copy.Count is not null)
        {
            target.Writer.Op(Mov, AsmWriter.Immediate(copy.Size), Rax);
            target.Writer.Op(Sub, Rcx, Rax);
            target.Writer.Op(Rep, Movsb);
            StringZero(Rax, Registers.ByteBits);
            return;
        }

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

    /// <summary>Below the live length the element is covered already; at or past it, the length becomes the index plus one.</summary>
    public void VisitGrow(IrGrow grow)
    {
        var covered = newLabel(CoveredStem);
        var length = target.Place(grow.Length);
        Registers.Load(target.Writer, grow.Length.Scalar, length, Rcx);
        var index = target.InRegister(grow.Index, Rax);
        target.Writer.Op(Cmp, Rcx, index);
        target.Writer.Op(Jb, covered);
        Lengthen(index, 1, grow.Length.Scalar.Bits, length);
        target.Writer.Label(covered);
    }

    /// <summary>An append's live length set to the length it read plus the count it wrote.</summary>
    public void VisitExtend(IrExtend extend) =>
        Lengthen(target.InRegister(extend.From, Rax), extend.Count, extend.Length.Scalar.Bits, target.Place(extend.Length));

    /// <summary>The live length of <paramref name="bits"/> at <paramref name="length"/> set to the word in <paramref name="from"/> plus <paramref name="count"/>, through %rcx.</summary>
    private void Lengthen(string from, int count, int bits, string length)
    {
        target.Writer.Op(Lea, AsmWriter.Memory(count, from), Rcx);
        target.Writer.Op(Mov, Registers.Named(Rcx, bits), length);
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

    /// <summary>The address is computed in the register the target lives in, or in %rax.</summary>
    public void VisitAddress(IrAddress address)
    {
        var into = target.Into(address.Target);
        target.Writer.Op(Lea, target.Memory(address.Of), into);
        target.Settle(into, address.Target);
    }
}
