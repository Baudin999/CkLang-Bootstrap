using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// A list's live length: the place it lies, how it is stored, and the most it may reach. Every reader and writer of a
/// length takes it from here, and all three come from the list's layout.
/// </summary>
public sealed record ListLength(IrPlace Place, IrScalar Kind, int Capacity)
{
    public static ListLength Of(IrPlace list, BoundedLayout layout) =>
        new(list.Plus(BoundedLayout.LengthOffset), new IrScalar(layout.LengthWidth, Signed: false), layout.Capacity);

    /// <summary>
    /// The place the element at the word <paramref name="at"/> of the list at <paramref name="list"/> lies. A constant
    /// index is a constant offset. A constant past the capacity, which a substituted argument can pass, never reaches
    /// its element, since the check before the access raises, so its place is the first element's.
    /// </summary>
    public static IrPlace ElementAt(IrPlace list, BoundedLayout layout, IrOperand at) =>
        at.Slot is { } index ? list.Plus(layout.ItemsOffset).Scaled(index, layout.Stride)
        : at.Value >= 0 && at.Value < layout.Capacity ? list.Plus(layout.ElementOffset((int)at.Value))
        : list.Plus(layout.ElementOffset(0));
}
