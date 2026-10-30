using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// How often one function's LIR names each of its word slots, a parameter's once more for its arrival. A slot a value
/// is stored in, as a list is, and a slot a direct location lies in, whose address the code takes, live in memory, so
/// neither is a word.
/// </summary>
public sealed class SlotUses : IIrInstructionVisitor, IIrTerminatorVisitor
{
    private readonly Dictionary<IrSlot, int> _counts = [];
    private readonly HashSet<IrSlot> _addressed = [];

    /// <summary>The uses of the slots of a function whose parameters arrive in <paramref name="parameters"/> and whose code is <paramref name="blocks"/>.</summary>
    public static SlotUses Of(IReadOnlyList<IrSlot> parameters, IReadOnlyList<IrBlock> blocks)
    {
        var uses = new SlotUses();
        foreach (var parameter in parameters)
        {
            uses.Word(parameter);
        }

        foreach (var block in blocks)
        {
            foreach (var instruction in block.Instructions)
            {
                instruction.Accept(uses);
            }

            block.Terminator.Accept(uses);
        }

        return uses;
    }

    /// <summary>Each word slot named, with how often it is named.</summary>
    public IEnumerable<(IrSlot Slot, int Count)> Words => _counts.Where(pair => !_addressed.Contains(pair.Key)).Select(pair => (pair.Key, pair.Value));

    public void VisitStore(IrStore store)
    {
        Word(store.Target);
        Operand(store.Value);
    }

    public void VisitLeaf(IrLeaf leaf)
    {
        Word(leaf.Target);
        foreach (var argument in leaf.Arguments)
        {
            Operand(argument);
        }
    }

    public void VisitCheckFits(IrCheckFits check) => Operand(check.Value);

    public void VisitLoad(IrLoad load)
    {
        Word(load.Target);
        Place(load.From);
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

    public void VisitZero(IrZero zero) => Location(zero.To);

    public void VisitCheckBound(IrCheckBound check) => Operand(check.Index);

    public void VisitGrow(IrGrow grow)
    {
        Operand(grow.Index);
        Place(grow.Length);
    }

    public void VisitExtend(IrExtend extend)
    {
        Operand(extend.From);
        Place(extend.Length);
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
        foreach (var argument in call.InRegisters.Concat(call.OnStack.Select(passed => passed.Word)))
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
    /// location lies in is addressed, so it lives in memory.
    /// </summary>
    private void Location(IrLocation at)
    {
        if (at.Indirect)
        {
            Word(at.Slot);
        }
        else
        {
            _addressed.Add(at.Slot);
        }
        if (at.Index is { } index)
        {
            Word(index);
        }
    }

    private void Word(IrSlot slot) => _counts[slot] = _counts.GetValueOrDefault(slot) + 1;
}
