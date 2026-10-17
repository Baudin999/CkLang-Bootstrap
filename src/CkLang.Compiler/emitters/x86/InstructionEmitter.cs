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
    /// The source's address in %rcx and the destination's in %rdx, then the bytes through %rax: 8 at a time, and a tail
    /// of 4, 2 and 1 as the size needs.
    /// </summary>
    public void VisitCopy(IrCopy copy)
    {
        target.Writer.Op(Lea, target.Memory(copy.From), Rcx);
        target.Writer.Op(Lea, target.Memory(copy.To), Rdx);
        var offset = 0;
        foreach (var bits in Registers.Widths)
        {
            var bytes = bits / Registers.ByteBits;
            for (; copy.Size - offset >= bytes; offset += bytes)
            {
                var scratch = Registers.Named(Rax, bits);
                target.Writer.Op(Mov, AsmWriter.Memory(offset, Rcx), scratch);
                target.Writer.Op(Mov, scratch, AsmWriter.Memory(offset, Rdx));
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
