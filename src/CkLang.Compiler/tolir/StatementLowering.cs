using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// A statement as the instruction it lowers to, emitted into <paramref name="lowering"/> after any its places need. A
/// copy of a list copies the bytes before its elements and a stride for each count of the source's live length, and
/// zeroes the rest; the source's slots past its live length hold zero, so the destination ends equal to it. A copy
/// between two places of one layout, one type or a newtype and its representation, copies that layout; a copy of a list
/// into a list of a larger bound is rebound. A float takes the SSE instructions <paramref name="floats"/> selects.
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

        if (layout is not BoundedLayout list)
        {
            return Emitted(new IrCopy(source, target, layout.Size, null, 0, 0));
        }

        var (offset, format) = list.Length;
        var count = new IrPlace(source with { Offset = source.Offset + offset }, format);
        return Emitted(new IrCopy(source, target, list.Size, count, list.Stride, list.ItemsOffset));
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
            Emitted(new IrCopy(source with { Offset = source.Offset + at }, target with { Offset = target.Offset + to }, bytes, null, 0, 0));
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

    /// <summary>The index of a check that claims n slots from it lies below the capacity less n, plus one.</summary>
    public bool VisitCheckBound(MirCheckBound check) =>
        Emitted(new IrCheckBound(lowering.Word(check.Slot.Index), Math.Max(lowering.Capacity(check.Slot.List) - check.Slots + 1, 0), check.Kind));

    public bool VisitGrow(MirGrow grow) => Emitted(new IrGrow(lowering.Word(grow.Index), lowering.Scalar(grow.Length)));

    public bool VisitExtend(MirExtend extend) => Emitted(new IrExtend(lowering.Word(extend.From), extend.Count, lowering.Scalar(extend.Length)));

    private bool Emitted(IrInstruction instruction)
    {
        lowering.Emit(instruction);
        return true;
    }
}
