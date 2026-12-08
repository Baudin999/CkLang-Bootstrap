using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// A statement as the instruction it lowers to, emitted into <paramref name="lowering"/> after any its places need. A
/// copy between two places of one layout, one type or a newtype and its representation, copies that layout, a list's
/// bits and every slot; a copy of a list into a list of a larger bound is rebound. A list's occupancy bits are the bit
/// string the layout layer lays out ahead of its slots. A float takes the SSE instructions <paramref name="floats"/>
/// selects.
/// </summary>
public sealed class StatementLowering(FunctionLowering lowering, FloatSelection floats) : IMirStatementVisitor<bool>
{
    /// <summary>The instructions the value lowers to, then the compare a leaf's check needs, as <see cref="Fitting"/> selects it.</summary>
    public bool VisitAssign(MirAssign assign)
    {
        assign.Value.Accept(new RvalueLowering(lowering, floats, assign.Target));
        return assign.Value is not MirLeaf leaf || Fitting.Compare(leaf, FunctionLowering.Slot(assign.Target)) is not { } compare || Emitted(compare);
    }

    public bool VisitCheckFits(MirCheckFits check) =>
        Fitting.Compare(lowering.Word(check.Value), lowering.Format(check.Value), check.Fits) is not { } compare || Emitted(compare);

    public bool VisitPut(MirPut put)
    {
        if (lowering.Float(put.Target.Type) is { } format)
        {
            floats.Put(format, lowering.Scalar(put.Target), put.Value);
            return true;
        }

        return Emitted(new IrPut(lowering.Scalar(put.Target), lowering.Word(put.Value)));
    }

    public bool VisitCopy(MirCopy copy)
    {
        var (source, target) = (lowering.Location(copy.From), lowering.Location(copy.To));
        var layout = lowering.Layouts.Of(copy.From.Type);
        if (layout is BoundedLayout from && lowering.Layouts.Of(copy.To.Type) is BoundedLayout into && into.Capacity != from.Capacity)
        {
            return Rebound(from, into, source, target);
        }

        return Emitted(new IrCopy(source, target, layout.Size));
    }

    /// <summary>
    /// A list at <paramref name="source"/> copied into a list of a larger bound at <paramref name="target"/>: each run of
    /// bytes the layout of <paramref name="into"/> copies from <paramref name="from"/>, then each run it zeroes.
    /// </summary>
    private bool Rebound(BoundedLayout from, BoundedLayout into, IrLocation source, IrLocation target)
    {
        var (copied, zeroed) = into.Rebound(from);
        foreach (var (at, to, bytes) in copied)
        {
            Emitted(new IrCopy(source with { Offset = source.Offset + at }, target with { Offset = target.Offset + to }, bytes));
        }

        foreach (var (at, bytes) in zeroed)
        {
            Emitted(new IrZero(target with { Offset = target.Offset + at }, bytes));
        }

        return true;
    }

    public bool VisitZero(MirZero zero)
    {
        var list = (BoundedLayout)lowering.Layouts.Of(zero.List.Type);
        var at = lowering.Location(zero.List);
        return Emitted(new IrZero(at with { Offset = at.Offset + list.ElementOffset(zero.From) }, (list.Capacity - zero.From) * list.Stride));
    }

    public bool VisitCheckBound(MirCheckBound check) =>
        Emitted(new IrCheckBound(lowering.Word(check.Slot.Index), lowering.Capacity(check.Slot.List), new IrDestination.Raise(check.Kind)));

    public bool VisitMark(MirMark mark) => Emitted(new IrMark(lowering.Bits(mark.List), lowering.Word(mark.Slot), mark.Filled));

    /// <summary>
    /// The bits of the first slots put, a run at a time as the layout layer lays them out, and every byte of the bits
    /// past them zeroed.
    /// </summary>
    public bool VisitOccupy(MirOccupy occupy)
    {
        var list = (BoundedLayout)lowering.Layouts.Of(occupy.List.Type);
        var at = lowering.Location(occupy.List);
        foreach (var (offset, format, value) in list.Filled(occupy.Count))
        {
            Emitted(new IrPut(new IrPlace(at with { Offset = at.Offset + offset }, format), FunctionLowering.Constant(value)));
        }

        var (emptied, bytes) = list.Emptied(occupy.Count);
        return bytes == 0 || Emitted(new IrZero(at with { Offset = at.Offset + emptied }, bytes));
    }

    /// <summary>A local starting a new value is no instruction: it tells the liveness alone what the bytes hold.</summary>
    public bool VisitFresh(MirFresh fresh) => true;

    private bool Emitted(IrInstruction instruction)
    {
        lowering.Emit(instruction);
        return true;
    }
}
