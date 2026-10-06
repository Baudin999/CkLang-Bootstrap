using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits the straight-line instructions of one function. Words go through %rax, a second operand through %rcx, and a
/// place's address through %rdx. Every check jumps to the stub of its raise.
/// </summary>
public sealed class InstructionEmitter(AsmWriter writer, Addresses addresses, Func<string, string> newLabel)
    : IIrInstructionVisitor
{
    private const string WritableStem = "writable";

    public void VisitConst(IrConst constant)
    {
        writer.Op(Movabs, AsmWriter.Immediate(constant.Value), Rax);
        writer.Op(Mov, Rax, addresses.Slot(constant.Target));
    }

    public void VisitLoad(IrLoad load)
    {
        Registers.Load(writer, load.Kind, addresses.Place(load.Source), Rax);
        writer.Op(Mov, Rax, addresses.Slot(load.Target));
    }

    public void VisitStore(IrStore store)
    {
        var target = addresses.Place(store.Target);
        writer.Op(Mov, addresses.Slot(store.Source), Rax);
        writer.Op(Mov, Registers.Named(Rax, store.Kind.Bytes), target);
    }

    public void VisitStoreConst(IrStoreConst store)
    {
        var target = addresses.Place(store.Target);
        writer.Op(Movabs, AsmWriter.Immediate(store.Value), Rax);
        writer.Op(Mov, Registers.Named(Rax, store.Kind.Bytes), target);
    }

    public void VisitCopy(IrCopy copy)
    {
        addresses.IntoRdx(copy.Source);
        writer.Op(Mov, Rdx, Rsi);
        addresses.IntoRdx(copy.Target);
        writer.Op(Mov, Rdx, Rdi);
        writer.Op(Mov, AsmWriter.Immediate(copy.Bytes), Rcx);
        writer.Op(RepMovsb);
    }

    public void VisitAdd(IrAdd add)
    {
        writer.Op(Mov, addresses.Slot(add.Left), Rax);
        writer.Op(X86Names.Add, addresses.Slot(add.Right), Rax);
        writer.Op(Jo, X86Emitter.RaiseSymbol(IrRaiseKind.IntegerOverflow));
        writer.Op(Mov, Rax, addresses.Slot(add.Target));
    }

    public void VisitLess(IrLess less)
    {
        writer.Op(Mov, addresses.Slot(less.Left), Rax);
        writer.Op(Cmp, addresses.Slot(less.Right), Rax);
        writer.Op(Setl, Al);
        writer.Op(Movzbq, Al, Rax);
        writer.Op(Mov, Rax, addresses.Slot(less.Target));
    }

    public void VisitNarrow(IrNarrow narrow)
    {
        var raise = X86Emitter.RaiseSymbol(IrRaiseKind.IntegerOverflow);
        writer.Op(Mov, addresses.Slot(narrow.Value), Rax);
        writer.Op(Movabs, AsmWriter.Immediate(narrow.Min), Rcx);
        writer.Op(Cmp, Rcx, Rax);
        writer.Op(Jl, raise);
        writer.Op(Movabs, AsmWriter.Immediate(narrow.Max), Rcx);
        writer.Op(Cmp, Rcx, Rax);
        writer.Op(Jg, raise);
    }

    public void VisitCheckRead(IrCheckRead check)
    {
        Registers.Load(writer, check.LengthKind, addresses.Place(check.Length), Rcx);
        writer.Op(Mov, addresses.Slot(check.Index), Rax);
        writer.Op(Cmp, Rcx, Rax);
        writer.Op(Jae, X86Emitter.RaiseSymbol(IrRaiseKind.ReadPastLength));
    }

    /// <summary>Below the length the slot is writable; at it, on a list below capacity, the length grows by one.</summary>
    public void VisitReserveWrite(IrReserveWrite reserve)
    {
        var raise = X86Emitter.RaiseSymbol(IrRaiseKind.WritePastLength);
        var writable = newLabel(WritableStem);
        var length = addresses.Place(reserve.Length);
        Registers.Load(writer, reserve.LengthKind, length, Rcx);
        writer.Op(Mov, addresses.Slot(reserve.Index), Rax);
        writer.Op(Cmp, Rcx, Rax);
        writer.Op(Jb, writable);
        writer.Op(Ja, raise);
        writer.Op(Cmp, AsmWriter.Immediate(reserve.Capacity), Rcx);
        writer.Op(Jae, raise);
        writer.Op(X86Names.Add, AsmWriter.Immediate(1), Rcx);
        writer.Op(Mov, Registers.Named(Rcx, reserve.LengthKind.Bytes), length);
        writer.Label(writable);
    }
}
