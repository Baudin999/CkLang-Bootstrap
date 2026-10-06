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

    /// <summary>The offset of element <paramref name="index"/> from the start of the value.</summary>
    public int ElementOffset(int index) => ItemsOffset + (index * Stride);
}
