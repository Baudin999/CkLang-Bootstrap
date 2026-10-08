using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// How a program's IR names each slot: how often, and whether always as a whole word inside its own function; and
/// which functions call. A slot is pinned to memory when an instruction names it any other way: as the base of a place
/// with an offset or an index, as a scalar narrower than a word, in a copy, or from another function, as a caller
/// writes a callee's parameter.
/// </summary>
public sealed class SlotUses : IIrInstructionVisitor, IIrTerminatorVisitor
{
    private readonly Dictionary<IrSlot, int> _counts = [];
    private readonly HashSet<IrSlot> _pinned = [];
    private readonly HashSet<string> _callers = [];
    private string _function = string.Empty;

    public static SlotUses Of(IrProgram program)
    {
        var uses = new SlotUses();
        foreach (var function in program.Functions)
        {
            uses._function = function.Symbol;
            foreach (var block in function.Blocks)
            {
                foreach (var instruction in block.Instructions)
                {
                    instruction.Accept(uses);
                }

                block.Terminator.Accept(uses);
            }
        }

        return uses;
    }

    /// <summary>Whether <paramref name="function"/> makes a call.</summary>
    public bool Calls(string function) => _callers.Contains(function);

    /// <summary>Each slot of <paramref name="function"/> named only as a whole word, with how often it is named.</summary>
    public IEnumerable<(IrSlot Slot, int Count)> Words(string function) =>
        _counts.Where(pair => pair.Key.Function == function && !_pinned.Contains(pair.Key))
            .Select(pair => (pair.Key, pair.Value));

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
        Operand(leaf.Left);
        Operand(leaf.Right);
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

    public void VisitCall(IrCall call)
    {
        _callers.Add(_function);
        if (call.Result is { } result)
        {
            Word(result);
        }
    }

    /// <summary>A scalar at a place: a whole word when the place is a slot itself and the scalar is a word wide.</summary>
    private void Place(IrPlace place, IrScalar kind)
    {
        if (place.IsSlot && kind.Bytes == QuadBytes)
        {
            Word(place.Slot);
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

    private void Word(IrSlot slot)
    {
        _counts[slot] = _counts.GetValueOrDefault(slot) + 1;
        if (slot.Function != _function)
        {
            _pinned.Add(slot);
        }
    }
}
