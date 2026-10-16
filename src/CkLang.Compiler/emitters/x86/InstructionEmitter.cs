using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Emits the straight-line instructions of one function. A word that lives in a register is read and written there;
/// any other goes through %rax, and a second operand through %rcx. Every check jumps to the stub of its raise.
/// </summary>
public sealed class InstructionEmitter(EmitTarget target, Func<string, string> newLabel)
    : IIrInstructionVisitor
{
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
}
