using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// How often one function's IR names each of its word slots, a parameter's once more for its arrival. A slot a value
/// is stored in, as a list is, is no word and is not counted.
/// </summary>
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

    public void VisitLoad(IrLoad load)
    {
        Word(load.Target);
        Place(load.Source);
    }

    public void VisitPut(IrPut put)
    {
        Place(put.Target);
        Operand(put.Value);
    }

    public void VisitCopy(IrCopy copy)
    {
        Location(copy.From);
        Location(copy.To);
        if (copy.Count is { } count)
        {
            Place(count);
        }
    }

    public void VisitCheckRead(IrCheckRead check)
    {
        Operand(check.Index);
        Place(check.Length);
    }

    public void VisitCheckWrite(IrCheckWrite check)
    {
        Operand(check.Index);
        Place(check.Length);
    }

    public void VisitReserveWrite(IrReserveWrite reserve)
    {
        Operand(reserve.Index);
        Place(reserve.Length);
    }

    public void VisitAddress(IrAddress address)
    {
        Word(address.Target);
        Location(address.Of);
    }

    public void VisitCall(IrCall call)
    {
        if (call.Target is { } result)
        {
            Word(result);
        }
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

    public void VisitReturn(IrReturn ret)
    {
        if (ret.Value is { } value)
        {
            Operand(value);
        }
    }

    public void VisitRaise(IrRaise raise)
    {
    }

    private void Operand(IrOperand operand) => operand.Match<Action>(slot => () => Word(slot), _ => () => { }, place => () => Place(place))();

    private void Place(IrPlace place) => Location(place.At);

    /// <summary>
    /// A location names its index as a word, and the slot of an indirect one, which holds an address. The slot a direct
    /// location lies in is no word, so it never takes a register.
    /// </summary>
    private void Location(IrLocation at)
    {
        if (at.Indirect)
        {
            Word(at.Slot);
        }
        if (at.Index is { } index)
        {
            Word(index);
        }
    }

    private void Word(IrSlot slot) => _counts[slot] = _counts.GetValueOrDefault(slot) + 1;
}
