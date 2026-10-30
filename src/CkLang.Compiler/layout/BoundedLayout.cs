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

    /// <summary>
    /// How a value of <paramref name="from"/>, a list of the same element with a capacity at most this one's, becomes a
    /// value of this layout: each run of its bytes copied, from its offset there to its offset here, and each run of
    /// bytes here zeroed. The header is an unsigned number, so it widens as one: its bytes copied and the bytes past them
    /// zeroed. Every slot keeps its index and its bytes, and every slot past the capacity of <paramref name="from"/> is
    /// zeroed, empty. The runs write every byte of the value, its padding included.
    /// </summary>
    public (IReadOnlyList<(int From, int To, int Bytes)> Copied, IReadOnlyList<(int At, int Bytes)> Zeroed) Rebound(BoundedLayout from)
    {
        if (from.Stride != Stride || from.Capacity > Capacity)
        {
            throw new InvalidOperationException(
                $"compiler bug: a list of {from.Capacity} slots of {from.Stride} bytes is rebound into {Capacity} slots of {Stride} bytes");
        }

        var header = LengthOffset + from.LengthExtent;
        var items = ItemsOffset + from.ItemsExtent;
        IReadOnlyList<(int At, int Bytes)> zeroed = [.. new[] { (header, ItemsOffset - header), (items, Size - items) }.Where(run => run.Item2 > 0)];
        return ([(LengthOffset, LengthOffset, from.LengthExtent), (from.ItemsOffset, ItemsOffset, from.ItemsExtent)], zeroed);
    }
}
