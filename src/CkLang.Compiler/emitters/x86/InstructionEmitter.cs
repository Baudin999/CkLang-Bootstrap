using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits the straight-line instructions of one function. Words go through %rax, a second operand through %rcx, and a
/// place's address through %rdx. Every check jumps to the stub of its raise.
/// </summary>
public sealed class InstructionEmitter(EmitTarget output, Func<string, string> newLabel)
    : IIrInstructionVisitor
{
    private const string WritableStem = "writable";

    private readonly AsmWriter _writer = output.Writer;
    private readonly Addresses _addresses = output.Addresses;
    private readonly LeafEmitter _leaves = new(output, newLabel);

    public void VisitConst(IrConst constant)
    {
        _writer.Op(Movabs, AsmWriter.Immediate(constant.Value), Rax);
        _writer.Op(Mov, Rax, _addresses.Slot(constant.Target));
    }

    public void VisitLoad(IrLoad load)
    {
        Registers.Load(_writer, load.Kind, _addresses.Place(load.Source), Rax);
        _writer.Op(Mov, Rax, _addresses.Slot(load.Target));
    }

    public void VisitStore(IrStore store)
    {
        var target = _addresses.Place(store.Target);
        _writer.Op(Mov, _addresses.Slot(store.Source), Rax);
        _writer.Op(Mov, Registers.Named(Rax, store.Kind.Bytes), target);
    }

    public void VisitStoreConst(IrStoreConst store)
    {
        var target = _addresses.Place(store.Target);
        _writer.Op(Movabs, AsmWriter.Immediate(store.Value), Rax);
        _writer.Op(Mov, Registers.Named(Rax, store.Kind.Bytes), target);
    }

    public void VisitCopy(IrCopy copy)
    {
        _addresses.IntoRdx(copy.Source);
        _writer.Op(Mov, Rdx, Rsi);
        _addresses.IntoRdx(copy.Target);
        _writer.Op(Mov, Rdx, Rdi);
        _writer.Op(Mov, AsmWriter.Immediate(copy.Bytes), Rcx);
        _writer.Op(RepMovsb);
    }

    public void VisitLeaf(IrLeaf leaf) => _leaves.Emit(leaf);

    public void VisitNarrow(IrNarrow narrow)
    {
        var raise = X86Emitter.RaiseSymbol(IrRaiseKind.IntegerOverflow);
        _writer.Op(Mov, _addresses.Slot(narrow.Value), Rax);
        _writer.Op(Movabs, AsmWriter.Immediate(narrow.Min), Rcx);
        _writer.Op(Cmp, Rcx, Rax);
        _writer.Op(Jl, raise);
        _writer.Op(Movabs, AsmWriter.Immediate(narrow.Max), Rcx);
        _writer.Op(Cmp, Rcx, Rax);
        _writer.Op(Jg, raise);
    }

    public void VisitCheckRead(IrCheckRead check)
    {
        Registers.Load(_writer, check.LengthKind, _addresses.Place(check.Length), Rcx);
        _writer.Op(Mov, _addresses.Slot(check.Index), Rax);
        _writer.Op(Cmp, Rcx, Rax);
        _writer.Op(Jae, X86Emitter.RaiseSymbol(IrRaiseKind.ReadPastLength));
    }

    /// <summary>Below the length the slot is writable; at it, on a list below capacity, the length grows by one.</summary>
    public void VisitReserveWrite(IrReserveWrite reserve)
    {
        var raise = X86Emitter.RaiseSymbol(IrRaiseKind.WritePastLength);
        var writable = newLabel(WritableStem);
        var length = _addresses.Place(reserve.Length);
        Registers.Load(_writer, reserve.LengthKind, length, Rcx);
        _writer.Op(Mov, _addresses.Slot(reserve.Index), Rax);
        _writer.Op(Cmp, Rcx, Rax);
        _writer.Op(Jb, writable);
        _writer.Op(Ja, raise);
        _writer.Op(Cmp, AsmWriter.Immediate(reserve.Capacity), Rcx);
        _writer.Op(Jae, raise);
        _writer.Op(X86Names.Add, AsmWriter.Immediate(1), Rcx);
        _writer.Op(Mov, Registers.Named(Rcx, reserve.LengthKind.Bytes), length);
        _writer.Label(writable);
    }
}
