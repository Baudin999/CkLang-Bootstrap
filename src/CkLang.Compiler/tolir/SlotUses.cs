using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// How often one function's LIR names each of its scalar slots, a word's or a float's, a parameter's once more for its
/// arrival. A slot a value is stored in, as a list is, and a slot a direct location lies in, whose address the code
/// takes, live in memory, so neither is a scalar slot.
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
            uses.Scalar(parameter);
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

    /// <summary>Each scalar slot named, with how often it is named.</summary>
    public IEnumerable<(IrSlot Slot, int Count)> Scalars => _counts.Where(pair => !_addressed.Contains(pair.Key)).Select(pair => (pair.Key, pair.Value));

    public void VisitStore(IrStore store)
    {
        Scalar(store.Target);
        Operand(store.Value);
    }

    public void VisitLeaf(IrLeaf leaf)
    {
        Scalar(leaf.Target);
        foreach (var argument in leaf.Arguments)
        {
            Operand(argument);
        }
    }

    public void VisitCheckFits(IrCheckFits check) => Operand(check.Value);

    public void VisitLoad(IrLoad load)
    {
        Scalar(load.Target);
        Place(load.From);
    }

    public void VisitPut(IrPut put)
    {
        Place(put.Target);
        Operand(put.Value);
    }

    public void VisitCheckBound(IrCheckBound check) => Operand(check.Index);

    public void VisitMark(IrMark mark)
    {
        Location(mark.Bits);
        Operand(mark.Bit);
    }

    public void VisitTestBit(IrTestBit test)
    {
        Scalar(test.Target);
        Location(test.Bits);
        Operand(test.Bit);
    }

    public void VisitAddress(IrAddress address)
    {
        Scalar(address.Target);
        Location(address.Of);
    }

    public void VisitStaticAddress(IrStaticAddress address) => Scalar(address.Target);

    public void VisitRegisterAddress(IrRegisterAddress address) => Location(address.Of);

    public void VisitMove(IrMove move)
    {
    }

    public void VisitRegisterLoad(IrRegisterLoad load)
    {
    }

    public void VisitArithmetic(IrArithmetic arithmetic)
    {
    }

    public void VisitStringMove(IrStringMove move)
    {
    }

    public void VisitStringStore(IrStringStore store)
    {
    }

    public void VisitJumpWhen(IrJumpWhen jump)
    {
    }

    public void VisitCodePoint(IrCodePoint point)
    {
    }

    public void VisitWordStore(IrWordStore store) => Scalar(store.Target);

    public void VisitFloatLoad(IrFloatLoad load) => Operand(load.From);

    public void VisitFloatStore(IrFloatStore store) => Scalar(store.Target);

    public void VisitFloatPut(IrFloatPut put) => Place(put.Target);

    public void VisitFloatPass(IrFloatPass pass)
    {
    }

    public void VisitFloatLeaf(IrFloatLeaf leaf) => Operand(leaf.Right);

    public void VisitFloatNegate(IrFloatNegate negate)
    {
    }

    public void VisitFloatConvert(IrFloatConvert convert) => Scalar(convert.Word);

    public void VisitFloatBits(IrFloatBits bits) => Scalar(bits.Target);

    public void VisitFloatWiden(IrFloatWiden widen) => Operand(widen.From);

    public void VisitFloatUnary(IrFloatUnary unary)
    {
    }

    public void VisitFloatCombine(IrFloatCombine combine)
    {
    }

    public void VisitFloatCheckRange(IrFloatCheckRange check)
    {
    }

    public void VisitFloatToWord(IrFloatToWord convert) => Scalar(convert.Target);

    public void VisitCall(IrCall call)
    {
        if ((call.Target ?? call.FloatTarget) is { } result)
        {
            Scalar(result);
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

    private void Operand(IrOperand operand) => operand.Match<Action>(slot => () => Scalar(slot), _ => () => { }, place => () => Place(place))();

    private void Place(IrPlace place) => Location(place.At);

    /// <summary>
    /// A location names its index as a word, and the slot of an indirect one, which holds an address. The slot a direct
    /// location lies in is addressed, so it lives in memory.
    /// </summary>
    private void Location(IrLocation at)
    {
        if (at.Indirect)
        {
            Scalar(at.Slot);
        }
        else
        {
            _addressed.Add(at.Slot);
        }
        if (at.Index is { } index)
        {
            Scalar(index);
        }
    }

    private void Scalar(IrSlot slot) => _counts[slot] = _counts.GetValueOrDefault(slot) + 1;
}
