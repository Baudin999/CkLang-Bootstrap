using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Where the element of the list at <paramref name="list"/> at an index lies: at a word another local holds, or at a
/// constant, which is a constant offset. A constant past the capacity, which the check before the access raises on,
/// never reaches its element, so its place is the first element's. A place holds one word index, so an element of a list
/// already reached at a word index, as in `rows[i][j]`, is refused at <paramref name="span"/> unless its index is a constant.
/// </summary>
public sealed class ElementPlace(MirLocation list, BoundedLayout layout, HirSpan span) : IMirOperandVisitor<MirLocation>
{
    public MirLocation VisitRead(MirRead read) =>
        list.Index is null
            ? list.Inner(layout.ElementOffset(0)) with { Index = read.Local, Stride = layout.Stride }
            : throw NotLowered.At(span, "a word index into a list that lies at a word index");

    /// <summary>An index is a word a local holds or a constant; a scalar loaded in place is only ever a leaf's operand.</summary>
    public MirLocation VisitLoaded(MirLoaded loaded) =>
        throw new InvalidOperationException("compiler bug: an index is a scalar loaded in place, which only a leaf's operand is");

    public MirLocation VisitConstant(MirConstant constant) =>
        list.Inner(layout.ElementOffset(constant.Value >= 0 && constant.Value < layout.Capacity ? (int)constant.Value : 0));
}
