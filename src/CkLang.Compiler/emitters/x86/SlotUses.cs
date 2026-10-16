using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>How often one function's IR names each of its slots, every one a word, a parameter's once more for its arrival.</summary>
public sealed class SlotUses : IIrInstructionVisitor, IIrTerminatorVisitor
{
    private readonly Dictionary<IrSlot, int> _counts = [];

    public static SlotUses Of(IrFunction function)
    {
        var uses = new SlotUses();
        foreach (var parameter in function.Parameters)
        {
            uses.Word(parameter);
        }

        foreach (var block in function.Blocks)
        {
            foreach (var instruction in block.Instructions)
            {
                instruction.Accept(uses);
            }

            block.Terminator.Accept(uses);
        }

        return uses;
    }

    /// <summary>Each slot named, with how often it is named.</summary>
    public IEnumerable<(IrSlot Slot, int Count)> Words => _counts.Select(pair => (pair.Key, pair.Value));

    public void VisitStore(IrStore store)
    {
        Word(store.Target);
        Operand(store.Source);
    }

    public void VisitLeaf(IrLeaf leaf)
    {
        Word(leaf.Target);
        foreach (var argument in leaf.Arguments)
        {
            Operand(argument);
        }
    }

    public void VisitNarrow(IrNarrow narrow) => Operand(narrow.Value);

    public void VisitCall(IrCall call)
    {
        Word(call.Target);
        foreach (var argument in call.Arguments)
        {
            Operand(argument);
        }
    }

    public void VisitJump(IrJump jump)
    {
    }

    public void VisitBranch(IrBranch branch)
    {
        Operand(branch.Test.Left);
        Operand(branch.Test.Right);
    }

    public void VisitReturn(IrReturn ret) => Operand(ret.Value);

    public void VisitRaise(IrRaise raise)
    {
    }

    private void Operand(IrOperand operand)
    {
        if (operand is IrOperand.InSlot read)
        {
            Word(read.Slot);
        }
    }

    private void Word(IrSlot slot) => _counts[slot] = _counts.GetValueOrDefault(slot) + 1;
}
