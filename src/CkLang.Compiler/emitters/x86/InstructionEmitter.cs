using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits the straight-line instructions of one function. A word that lives in a register is read and written there;
/// any other goes through %rax, a second operand through %rcx, and a place's address through %rdx. Every check jumps
/// to the stub of its raise.
/// </summary>
public sealed class InstructionEmitter(EmitTarget target, Func<string, string> newLabel)
    : IIrInstructionVisitor
{
    private const string WritableStem = "writable";

    private readonly LeafEmitter _leaves = new(target, newLabel);

    /// <summary>A target that lives in a register is loaded straight into it; one in memory through %rax.</summary>
    public void VisitLoad(IrLoad load)
    {
        var into = target.Into(load.Target);
        Registers.Load(target.Writer, load.Kind, target.Place(load.Source, load.Kind.Bytes), into);
        target.Settle(into, load.Target);
    }

    /// <summary>
    /// A constant that fits 32 bits is stored as an immediate, and a target that lives in a register is loaded straight
    /// from the word. Any other word is stored from its register, or through %rax.
    /// </summary>
    public void VisitStore(IrStore store)
    {
        if (store.Target.IsSlot && target.Register(store.Target.Slot) is { } register)
        {
            target.Load(store.Source, register);
            return;
        }

        var destination = target.Place(store.Target, store.Kind.Bytes);
        if (EmitTarget.Immediate(store.Source) is { } immediate)
        {
            target.Writer.Op(Registers.Store(store.Kind.Bytes), immediate, destination);
            return;
        }

        var source = target.InRegister(store.Source, Rax);
        target.Writer.Op(Mov, Registers.Named(source, store.Kind.Bytes), destination);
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
        var raise = X86Emitter.RaiseSymbol(RaiseKind.IntegerOverflow);
        var value = target.InRegister(narrow.Value, Rax);
        target.Writer.Op(Cmp, target.Operand(narrow.Min, Rcx), value);
        target.Writer.Op(Jl, raise);
        target.Writer.Op(Cmp, target.Operand(narrow.Max, Rcx), value);
        target.Writer.Op(Jg, raise);
    }

    public void VisitCheckRead(IrCheckRead check)
    {
        Registers.Load(target.Writer, check.LengthKind, target.Place(check.Length, check.LengthKind.Bytes), Rcx);
        target.Writer.Op(Cmp, Rcx, target.InRegister(check.Index, Rax));
        target.Writer.Op(Jae, X86Emitter.RaiseSymbol(RaiseKind.ReadPastLength));
    }

    /// <summary>Below the length the slot is writable; at it, on a list below capacity, the length grows by one.</summary>
    public void VisitReserveWrite(IrReserveWrite reserve)
    {
        var raise = X86Emitter.RaiseSymbol(RaiseKind.WritePastLength);
        var writable = newLabel(WritableStem);
        var length = target.Place(reserve.Length, reserve.LengthKind.Bytes);
        Registers.Load(target.Writer, reserve.LengthKind, length, Rcx);
        target.Writer.Op(Cmp, Rcx, target.InRegister(reserve.Index, Rax));
        target.Writer.Op(Jb, writable);
        target.Writer.Op(Ja, raise);
        target.Writer.Op(Cmp, AsmWriter.Immediate(reserve.Capacity), Rcx);
        target.Writer.Op(Jae, raise);
        target.Writer.Op(X86Names.Add, AsmWriter.Immediate(1), Rcx);
        target.Writer.Op(Mov, Registers.Named(Rcx, reserve.LengthKind.Bytes), length);
        target.Writer.Label(writable);
    }
}
