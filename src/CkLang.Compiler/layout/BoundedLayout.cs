using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Layout;

/// <summary>
/// A `String&lt;N&gt;` or `List&lt;T, N&gt;`, stored inline: the live length first, in the narrowest unsigned integer
/// that holds N, then N element slots of <see cref="Stride"/> bytes from <see cref="ItemsOffset"/>.
/// </summary>
public sealed record BoundedLayout(int Size, int Alignment, int LengthWidth, int ItemsOffset, int Stride, int Capacity)
    : TypeLayout(Size, Alignment)
{
    /// <summary>The live length comes first.</summary>
    public const int LengthOffset = 0;

    /// <summary>Where the live length lies and how it is stored: an unsigned scalar of the length's width.</summary>
    public (int Offset, IntegerFormat Format) Length => (LengthOffset, new(LengthWidth * LayoutRules.BitsPerByte, Signed: false));

    /// <summary>The bytes the live length takes.</summary>
    public int LengthExtent => LengthWidth;

    /// <summary>The offset of element <paramref name="index"/> from the start of the value.</summary>
    public int ElementOffset(int index) => ItemsOffset + (index * Stride);

    /// <summary>The bytes the N element slots take together.</summary>
    public int ItemsExtent => Capacity * Stride;
}
