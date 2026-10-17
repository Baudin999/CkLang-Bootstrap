using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Where the element of the list at <paramref name="list"/> at an index lies: at a word another local holds, or at a
/// constant, which is a constant offset. A constant past the capacity, which the check before the access raises on,
/// never reaches its element, so its place is the first element's. A list reached at a word index already, an element of
/// a list, is only ever copied whole, so its own elements are reached at constants.
/// </summary>
public sealed class ElementPlace(MirLocation list, BoundedLayout layout) : IMirOperandVisitor<MirLocation>
{
    public MirLocation VisitRead(MirRead read) =>
        list.Index is null
            ? list.Inner(layout.ElementOffset(0)) with { Index = read.Local, Stride = layout.Stride }
            : throw new InvalidOperationException("compiler bug: an element of a list reached at a word index was indexed at a word again");

    public MirLocation VisitConstant(MirConstant constant) =>
        list.Inner(layout.ElementOffset(constant.Value >= 0 && constant.Value < layout.Capacity ? (int)constant.Value : 0));
}
