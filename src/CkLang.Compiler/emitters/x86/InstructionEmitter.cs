using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits the straight-line instructions of one function. A word that lives in a register is read and written there;
/// any other goes through %rax, a second operand through %rcx, and a place's index through %rdx. Every check jumps to the
/// stub of its raise.
/// </summary>
public sealed class InstructionEmitter(EmitTarget target, Func<string, string> newLabel)
    : IIrInstructionVisitor
{
    private const string WritableStem = "writable";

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

    private readonly LeafEmitter _leaves = new(target, newLabel);

    /// <summary>
    /// A target that lives in a register is loaded straight from the word. A constant that fits 32 bits is stored as an
    /// immediate; any other word is stored from its register, or through %rax.
    /// </summary>
    public void VisitStore(IrStore store)
    {
        if (target.Register(store.Target) is { } register)
        {
            target.Load(store.Source, register);
            return;
        }

        var destination = target.Slot(store.Target);
        if (EmitTarget.Immediate(store.Source) is { } immediate)
        {
            target.Writer.Op(Movq, immediate, destination);
            return;
        }

        target.Writer.Op(Mov, target.InRegister(store.Source, Rax), destination);
    }

    public void VisitLeaf(IrLeaf leaf) => _leaves.Emit(leaf);

    public void VisitNarrow(IrNarrow narrow)
    {
        var raise = X86Emitter.RaiseSymbol(RaiseKind.IntegerOverflow);
        var value = target.InRegister(narrow.Value, Rax);
        target.Writer.Op(Cmp, target.Operand(narrow.Min, Rcx), value);
        target.Writer.Op(Jl, raise);
        target.Writer.Op(Cmp, target.Operand(narrow.Max, Rcx), value);
        target.Writer.Op(Jg, raise);
    }

    /// <summary>A target that lives in a register is loaded straight into it; one in memory through %rax.</summary>
    public void VisitLoad(IrLoad load)
    {
        var into = target.Into(load.Target);
        Registers.Load(target.Writer, load.Source.Scalar, target.Place(load.Source), into);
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
    /// A copy of a fixed size up to <see cref="UnrolledCopyBytes"/> moves its bytes through %rax, the source's address in
    /// %rcx and the destination's in %rdx: 8 at a time, and a tail of 4, 2 and 1 as the size needs. A larger one, or one
    /// whose size counts at run time, is a string move from %rsi to %rdi: `rep movsq` and the tail of a fixed size, and
    /// `rep movsb` of a size counted into %rcx. No slot lives in %rcx, %rsi or %rdi, and the direction flag is clear, as
    /// the System V ABI keeps it.
    /// </summary>
    public void VisitCopy(IrCopy copy)
    {
        if (copy.Count is null && copy.Size <= UnrolledCopyBytes)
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
            target.Writer.Op(X86Names.Add, AsmWriter.Immediate(copy.Size), Rcx);
        }
        target.Writer.Op(Lea, target.Memory(copy.From), Rax);
        target.Writer.Op(Lea, target.Memory(copy.To), Rdi);
        target.Writer.Op(Mov, Rax, Rsi);
        if (copy.Count is not null)
        {
            target.Writer.Op(Rep, Movsb);
            return;
        }

        const int quad = Registers.QuadBits / Registers.ByteBits;
        target.Writer.Op(Mov, AsmWriter.Immediate(copy.Size / quad), Rcx);
        target.Writer.Op(Rep, Movsq);
        Moves(copy.Size % quad, (_, bits) => target.Writer.Op(StringMoves[bits]));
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

    public void VisitCheckRead(IrCheckRead check)
    {
        CompareLength(check.Index, check.Length, target.Place(check.Length));
        target.Writer.Op(Jae, X86Emitter.RaiseSymbol(RaiseKind.ReadPastLength));
    }

    /// <summary>Below the length the element is writable; at it, on a list below its capacity, it is too. Nothing changes.</summary>
    public void VisitCheckWrite(IrCheckWrite check)
    {
        var writable = newLabel(WritableStem);
        CheckWritable(check.Index, check.Length, check.Capacity, writable);
        target.Writer.Label(writable);
    }

    /// <summary>Below the length the element is writable; at it, on a list below its capacity, the length grows by one.</summary>
    public void VisitReserveWrite(IrReserveWrite reserve)
    {
        var writable = newLabel(WritableStem);
        var length = CheckWritable(reserve.Index, reserve.Length, reserve.Capacity, writable);
        target.Writer.Op(X86Names.Add, AsmWriter.Immediate(1), Rcx);
        target.Writer.Op(Mov, Registers.Named(Rcx, reserve.Length.Scalar.Bits), length);
        target.Writer.Label(writable);
    }

    /// <summary>
    /// Jumps to <paramref name="writable"/> below the live length, raises past it or at a full list, and falls through at
    /// the length with it in %rcx. Answers the length's memory operand.
    /// </summary>
    private string CheckWritable(IrOperand index, IrPlace length, int capacity, string writable)
    {
        var raise = X86Emitter.RaiseSymbol(RaiseKind.WritePastLength);
        var place = target.Place(length);
        CompareLength(index, length, place);
        target.Writer.Op(Jb, writable);
        target.Writer.Op(Ja, raise);
        target.Writer.Op(Cmp, AsmWriter.Immediate(capacity), Rcx);
        target.Writer.Op(Jae, raise);
        return place;
    }

    /// <summary>The address is computed in the register the target lives in, or in %rax.</summary>
    public void VisitAddress(IrAddress address)
    {
        var into = target.Into(address.Target);
        target.Writer.Op(Lea, target.Memory(address.Of), into);
        target.Settle(into, address.Target);
    }

    /// <summary>The live length at <paramref name="length"/>, loaded into %rcx, compared with <paramref name="index"/>.</summary>
    private void CompareLength(IrOperand index, IrPlace length, string place)
    {
        Registers.Load(target.Writer, length.Scalar, place, Rcx);
        target.Writer.Op(Cmp, Rcx, target.InRegister(index, Rax));
    }
}
