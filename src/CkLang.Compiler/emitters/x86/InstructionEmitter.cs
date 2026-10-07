using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits the straight-line instructions of one function. Words go through %rax, a second operand through %rcx, and a
/// place's address through %rdx. Every check jumps to the stub of its raise.
/// </summary>
public sealed class InstructionEmitter(EmitTarget target, Func<string, string> newLabel)
    : IIrInstructionVisitor
{
    private const string WritableStem = "writable";

    private readonly LeafEmitter _leaves = new(target, newLabel);

    public void VisitConst(IrConst constant)
    {
        target.Writer.Op(Movabs, AsmWriter.Immediate(constant.Value), Rax);
        target.Writer.Op(Mov, Rax, target.Slot(constant.Target));
    }

    public void VisitLoad(IrLoad load)
    {
        Registers.Load(target.Writer, load.Kind, target.Place(load.Source), Rax);
        target.Writer.Op(Mov, Rax, target.Slot(load.Target));
    }

    public void VisitStore(IrStore store)
    {
        var destination = target.Place(store.Target);
        target.Writer.Op(Mov, target.Slot(store.Source), Rax);
        target.Writer.Op(Mov, Registers.Named(Rax, store.Kind.Bytes), destination);
    }

    public void VisitStoreConst(IrStoreConst store)
    {
        var destination = target.Place(store.Target);
        target.Writer.Op(Movabs, AsmWriter.Immediate(store.Value), Rax);
        target.Writer.Op(Mov, Registers.Named(Rax, store.Kind.Bytes), destination);
    }

    public void VisitCopy(IrCopy copy)
    {
        target.IntoRdx(copy.Source);
        target.Writer.Op(Mov, Rdx, Rsi);
        target.IntoRdx(copy.Target);
        target.Writer.Op(Mov, Rdx, Rdi);
        target.Writer.Op(Mov, AsmWriter.Immediate(copy.Bytes), Rcx);
        target.Writer.Op(RepMovsb);
    }

    public void VisitLeaf(IrLeaf leaf) => _leaves.Emit(leaf);

    public void VisitNarrow(IrNarrow narrow)
    {
        var raise = X86Emitter.RaiseSymbol(IrRaiseKind.IntegerOverflow);
        target.Writer.Op(Mov, target.Slot(narrow.Value), Rax);
        target.Writer.Op(Movabs, AsmWriter.Immediate(narrow.Min), Rcx);
        target.Writer.Op(Cmp, Rcx, Rax);
        target.Writer.Op(Jl, raise);
        target.Writer.Op(Movabs, AsmWriter.Immediate(narrow.Max), Rcx);
        target.Writer.Op(Cmp, Rcx, Rax);
        target.Writer.Op(Jg, raise);
    }

    public void VisitCheckRead(IrCheckRead check)
    {
        Registers.Load(target.Writer, check.LengthKind, target.Place(check.Length), Rcx);
        target.Writer.Op(Mov, target.Slot(check.Index), Rax);
        target.Writer.Op(Cmp, Rcx, Rax);
        target.Writer.Op(Jae, X86Emitter.RaiseSymbol(IrRaiseKind.ReadPastLength));
    }

    /// <summary>Below the length the slot is writable; at it, on a list below capacity, the length grows by one.</summary>
    public void VisitReserveWrite(IrReserveWrite reserve)
    {
        var raise = X86Emitter.RaiseSymbol(IrRaiseKind.WritePastLength);
        var writable = newLabel(WritableStem);
        var length = target.Place(reserve.Length);
        Registers.Load(target.Writer, reserve.LengthKind, length, Rcx);
        target.Writer.Op(Mov, target.Slot(reserve.Index), Rax);
        target.Writer.Op(Cmp, Rcx, Rax);
        target.Writer.Op(Jb, writable);
        target.Writer.Op(Ja, raise);
        target.Writer.Op(Cmp, AsmWriter.Immediate(reserve.Capacity), Rcx);
        target.Writer.Op(Jae, raise);
        target.Writer.Op(X86Names.Add, AsmWriter.Immediate(1), Rcx);
        target.Writer.Op(Mov, Registers.Named(Rcx, reserve.LengthKind.Bytes), length);
        target.Writer.Label(writable);
    }
}
