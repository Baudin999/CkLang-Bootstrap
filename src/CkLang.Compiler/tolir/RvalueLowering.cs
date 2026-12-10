using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// What an assignment into the local <paramref name="target"/> lowers to, emitted into <paramref name="lowering"/> with
/// its places lowered there: a word's instruction, or the SSE instructions <paramref name="floats"/> selects for a
/// float.
/// </summary>
public sealed class RvalueLowering(FunctionLowering lowering, FloatSelection floats, MirLocal target) : IMirRvalueVisitor<bool>
{
    private IrSlot Slot => FunctionLowering.Slot(target);

    public bool VisitUse(MirUse use)
    {
        if (lowering.Float(Slot) is { } format)
        {
            floats.Move(format, Slot, use.Operand);
            return true;
        }

        return Emitted(new IrStore(Slot, lowering.Word(use.Operand)));
    }

    /// <summary>
    /// A leaf over words is its one instruction; a leaf that rounds a float to an integer takes the SSE instructions
    /// <paramref name="floats"/> selects.
    /// </summary>
    public bool VisitLeaf(MirLeaf leaf)
    {
        if (FloorOperations.Rounds(leaf.Operation))
        {
            floats.Round(Slot, leaf);
            return true;
        }

        var arguments = leaf.Arguments.Select(lowering.Word).ToList();
        return Emitted(new IrLeaf(leaf.Operation, leaf.At, Slot, arguments, Fitting.Check(leaf)) { Wraps = leaf.Wraps });
    }

    public bool VisitFloat(MirFloat number)
    {
        floats.Leaf(target, number);
        return true;
    }

    public bool VisitToFloat(MirToFloat conversion)
    {
        floats.Convert(Slot, conversion.Value);
        return true;
    }

    public bool VisitLoad(MirLoad load)
    {
        if (lowering.Float(Slot) is { } format)
        {
            floats.Load(format, Slot, lowering.Scalar(load.Source));
            return true;
        }

        return Emitted(new IrLoad(Slot, lowering.Scalar(load.Source)));
    }

    public bool VisitAddress(MirAddress address) => Emitted(new IrAddress(Slot, lowering.Location(address.Of)));

    public bool VisitStaticAddress(MirStaticAddress address) => Emitted(new IrStaticAddress(Slot, StaticLowering.Symbol(address.Static)));

    /// <summary>The first clear bit of the list's bits, which is its capacity when every slot is filled: every bit past it is 0.</summary>
    public bool VisitFirstEmpty(MirFirstEmpty first) =>
        Emitted(new IrFirstClear(Slot, lowering.Bits(first.List), ((BoundedLayout)lowering.Layouts.Of(first.List.Type)).Bits.Bytes));

    public bool VisitFilled(MirFilled filled) => Emitted(new IrTestBit(Slot, lowering.Bits(filled.List), lowering.Word(filled.Slot)));

    /// <summary>The span of an entry, the u16 Linux's linux_dirent64 holds at <see cref="IrTarget.EntrySpanAt"/> of its record.</summary>
    public bool VisitEntrySpan(MirEntrySpan span)
    {
        var record = lowering.Location(span.Record);
        var at = record with { Offset = record.Offset + IrTarget.EntrySpanAt };
        return Emitted(new IrLoad(Slot, new IrPlace(at, IrTarget.EntrySpanFormat)));
    }

    /// <summary>Where an entry's name starts: <see cref="IrTarget.EntryNameAt"/> bytes past the start of its record.</summary>
    public bool VisitEntryName(MirEntryName name)
    {
        var start = FunctionLowering.Constant(IrTarget.EntryNameAt);
        return Emitted(new IrLeaf(FloorOperation.Add, IntegerFormat.Word(signed: true), Slot, [lowering.Word(name.Record), start], null));
    }

    private bool Emitted(IrInstruction instruction)
    {
        lowering.Emit(instruction);
        return true;
    }
}
