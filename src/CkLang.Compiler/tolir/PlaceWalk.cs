using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// A place's steps walked one at a time from its local, a value of <see cref="Type"/> at <see cref="At"/>, each moving
/// the location by the offset and stride the layout layer gives it. A tag or a live length is stored in a width the
/// layout layer picks, <see cref="Stored"/>. An x86 address holds one index, so a second index first takes the address
/// reached so far into a temporary of <paramref name="lowering"/>. A pointer is only ever a local of the address type,
/// read through where it lies.
/// </summary>
public sealed class PlaceWalk(FunctionLowering lowering, IrLocation at, TypeId type) : IMirStepVisitor<bool>
{
    public IrLocation At { get; private set; } = at;

    /// <summary>The type of the value the steps walked so far reach.</summary>
    public TypeId Type { get; private set; } = type;

    /// <summary>How the scalar a tag or a length step reaches is stored, or null for a scalar stored as its type is.</summary>
    public IntegerFormat? Stored { get; private set; }

    private Layouts Layouts => lowering.Layouts;

    public bool VisitField(MirField field) => Moved(field, ((RecordLayout)Layouts.Of(Type)).Fields[field.Field].Offset);

    public bool VisitVariant(MirVariant variant) => Moved(variant, ((DataLayout)Layouts.Of(Type)).PayloadOffset);

    public bool VisitTag(MirTag tag)
    {
        var (offset, format) = ((DataLayout)Layouts.Of(Type)).TagPlace;
        Stored = format;
        return Moved(tag, offset);
    }

    public bool VisitLength(MirLength length)
    {
        var (offset, format) = ((BoundedLayout)Layouts.Of(length.List)).Length;
        Stored = format;
        return Moved(length, offset);
    }

    /// <summary>
    /// A constant slot is a constant offset. A constant past the capacity, which the check before the access raises on,
    /// never reaches its element, so its place is the first element's. A slot a word names is that word scaled by the
    /// stride.
    /// </summary>
    public bool VisitIndex(MirIndex index)
    {
        var list = (BoundedLayout)Layouts.Of(index.List);
        if (index.Index is MirConstant constant)
        {
            var slot = constant.Value >= 0 && constant.Value < list.Capacity ? (int)constant.Value : 0;
            return Moved(index, list.ElementOffset(slot + index.Past));
        }

        if (index.Index is not MirRead word)
        {
            throw new InvalidOperationException("compiler bug: an index is a scalar loaded in place, which only a leaf's operand is");
        }

        if (At.Index is not null)
        {
            var pointer = lowering.Temporary();
            lowering.Emit(new IrAddress(pointer, At));
            At = new IrLocation(pointer, Indirect: true, 0, null, 0);
        }

        At = At with { Index = FunctionLowering.Slot(word.Local), Stride = list.Stride };
        return Moved(index, list.ElementOffset(index.Past));
    }

    /// <summary>
    /// The bytes at the address a word local holds, read through where it lies. No value holds a pointer, so a deref is
    /// only ever a place's first step.
    /// </summary>
    public bool VisitDeref(MirDeref deref)
    {
        At = At is { Indirect: false, Offset: 0, Index: null }
            ? At with { Indirect = true }
            : throw new InvalidOperationException("compiler bug: a place reads a pointer past its first step, and no value holds one");
        Type = deref.Type;
        return true;
    }

    private bool Moved(MirStep step, int offset)
    {
        At = At with { Offset = At.Offset + offset };
        Type = step.Type;
        return true;
    }
}
