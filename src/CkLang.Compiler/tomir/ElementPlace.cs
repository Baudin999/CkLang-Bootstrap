using CkLang.Compiler.Foundation;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The place of the element of the list in <paramref name="local"/> at an index: a word another local holds, or a
/// constant, which is a constant offset. A constant past the capacity, which the check before the access raises on,
/// never reaches its element, so its place is the first element's.
/// </summary>
public sealed class ElementPlace(MirLocal local, BoundedLayout layout, IntegerFormat format) : IMirOperandVisitor<MirPlace>
{
    public MirPlace VisitRead(MirRead read) => new(local, layout.ElementOffset(0), read.Local, layout.Stride, format);

    public MirPlace VisitConstant(MirConstant constant) =>
        new(local, layout.ElementOffset(constant.Value >= 0 && constant.Value < layout.Capacity ? (int)constant.Value : 0), null, 0, format);
}
