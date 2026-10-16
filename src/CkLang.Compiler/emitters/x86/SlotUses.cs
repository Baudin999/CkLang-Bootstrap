using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// How one function's IR names each of its slots: how often, and whether always as a whole scalar of one width. A word
/// an operand reads is a scalar 8 bytes wide. A slot is pinned to memory when an instruction names it any other way: as
/// the base of a place with an offset or an index, as scalars of two widths, or in a copy.
/// </summary>
public sealed class SlotUses : IIrInstructionVisitor, IIrTerminatorVisitor
{
    private readonly Dictionary<IrSlot, int> _counts = [];
    private readonly Dictionary<IrSlot, int> _widths = [];
    private readonly HashSet<IrSlot> _pinned = [];

    public static SlotUses Of(IrFunction function)
    {
        var uses = new SlotUses();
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

    /// <summary>Each slot named only as a whole scalar of one width, with how often it is named.</summary>
    public IEnumerable<(IrSlot Slot, int Count)> Words =>
        _counts.Where(pair => !_pinned.Contains(pair.Key)).Select(pair => (pair.Key, pair.Value));

    public void VisitLoad(IrLoad load)
    {
        Word(load.Target);
        Place(load.Source, load.Kind);
    }

    public void VisitStore(IrStore store)
    {
        Place(store.Target, store.Kind);
        Operand(store.Source);
    }

    public void VisitCopy(IrCopy copy)
    {
        Memory(copy.Target);
        Memory(copy.Source);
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

    public void VisitCheckRead(IrCheckRead check)
    {
        Operand(check.Index);
        Place(check.Length, check.LengthKind);
    }

    public void VisitReserveWrite(IrReserveWrite reserve)
    {
        Operand(reserve.Index);
        Place(reserve.Length, reserve.LengthKind);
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

    /// <summary>A scalar at a place: a whole scalar when the place is a slot itself.</summary>
    private void Place(IrPlace place, IrScalar kind)
    {
        if (place.IsSlot)
        {
            Scalar(place.Slot, kind.Bytes);
            return;
        }

        Memory(place);
    }

    /// <summary>A place whose address an instruction needs: its slot is pinned, and each index is read as a word.</summary>
    private void Memory(IrPlace place)
    {
        Word(place.Slot);
        _pinned.Add(place.Slot);
        foreach (var scale in place.Scales)
        {
            Word(scale.Index);
        }
    }

    private void Operand(IrOperand operand)
    {
        if (operand is IrOperand.InSlot read)
        {
            Word(read.Slot);
        }
    }

    private void Word(IrSlot slot) => Scalar(slot, QuadBytes);

    /// <summary>The slot named as a whole scalar <paramref name="bytes"/> wide; pinned when another width names it too.</summary>
    private void Scalar(IrSlot slot, int bytes)
    {
        _counts[slot] = _counts.GetValueOrDefault(slot) + 1;
        if (_widths.GetValueOrDefault(slot, bytes) != bytes)
        {
            _pinned.Add(slot);
        }

        _widths[slot] = bytes;
    }
}
