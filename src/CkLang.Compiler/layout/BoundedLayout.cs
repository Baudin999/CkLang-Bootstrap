using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Layout;

/// <summary>
/// A `List&lt;T, N&gt;`, a `String&lt;N&gt;` among them, stored inline: its occupancy bits first, one per slot, packed
/// in the <see cref="BitsExtent"/> bytes that hold N bits, bit i being bit i mod 8 of byte i / 8, 1 for a filled slot
/// and 0 for an empty one; then N element slots of <see cref="Stride"/> bytes from <see cref="ItemsOffset"/>. A bit
/// past N is always 0.
/// </summary>
public sealed record BoundedLayout(int Size, int Alignment, int BitsExtent, int ItemsOffset, int Stride, int Capacity)
    : TypeLayout(Size, Alignment)
{
    /// <summary>The occupancy bits come first.</summary>
    private const int BitsOffset = 0;

    /// <summary>The widths, in bytes, a run of the bits is written in, widest first.</summary>
    private static readonly int[] Widths = [8, 4, 2, 1];

    /// <summary>The bits of the widest run.</summary>
    private const int WordBits = 64;

    /// <summary>Where the occupancy bits lie and the bytes they take.</summary>
    public (int Offset, int Bytes) Bits => (BitsOffset, BitsExtent);

    /// <summary>The offset of element <paramref name="index"/> from the start of the value.</summary>
    public int ElementOffset(int index) => ItemsOffset + (index * Stride);

    /// <summary>The bytes the N element slots take together.</summary>
    public int ItemsExtent => Capacity * Stride;

    /// <summary>
    /// The bits of a list whose first <paramref name="count"/> slots are filled and every other empty: the bytes from
    /// <see cref="BitsOffset"/> that hold a 1, each run by its offset, how it is stored, an unsigned scalar of its width,
    /// widest first, and the value its bytes hold; every byte of the bits past them holds 0, the run
    /// <see cref="Emptied"/> answers.
    /// </summary>
    public IEnumerable<(int Offset, IntegerFormat Format, ulong Value)> Filled(int count)
    {
        var bytes = LayoutRules.BitBytes(count);
        var at = 0;
        foreach (var width in Widths)
        {
            for (; bytes - at >= width; at += width)
            {
                var below = Math.Clamp(count - (at * LayoutRules.BitsPerByte), 0, width * LayoutRules.BitsPerByte);
                yield return (BitsOffset + at, new(width * LayoutRules.BitsPerByte, Signed: false), below == 0 ? 0 : ~0UL >> (WordBits - below));
            }
        }
    }

    /// <summary>
    /// The bytes of the bits past those that hold the bits of the first <paramref name="count"/> slots, by their offset
    /// and how many they are, which hold 0 when only those slots are filled.
    /// </summary>
    public (int At, int Bytes) Emptied(int count)
    {
        var filled = LayoutRules.BitBytes(count);
        return (BitsOffset + filled, BitsExtent - filled);
    }

    /// <summary>
    /// How a value of <paramref name="from"/>, a list of the same element with a capacity at most this one's, becomes a
    /// value of this layout: each run of its bytes copied, from its offset there to its offset here, and each run of
    /// bytes here zeroed. Its bits are copied, so every slot keeps its bit, and the bits past them are zeroed, every
    /// slot past the capacity of <paramref name="from"/> empty. Every slot keeps its index and its bytes, and every
    /// slot past the capacity of <paramref name="from"/> is zeroed. The runs write every byte of the value, its padding
    /// included.
    /// </summary>
    public (IReadOnlyList<(int From, int To, int Bytes)> Copied, IReadOnlyList<(int At, int Bytes)> Zeroed) Rebound(BoundedLayout from)
    {
        if (from.Stride != Stride || from.Capacity > Capacity)
        {
            throw new InvalidOperationException(
                $"compiler bug: a list of {from.Capacity} slots of {from.Stride} bytes is rebound into {Capacity} slots of {Stride} bytes");
        }

        var bits = BitsOffset + from.BitsExtent;
        var items = ItemsOffset + from.ItemsExtent;
        IReadOnlyList<(int At, int Bytes)> zeroed = [.. new[] { (bits, ItemsOffset - bits), (items, Size - items) }.Where(run => run.Item2 > 0)];
        IReadOnlyList<(int From, int To, int Bytes)> copied =
            [.. new[] { (BitsOffset, BitsOffset, from.BitsExtent), (from.ItemsOffset, ItemsOffset, from.ItemsExtent) }.Where(run => run.Item3 > 0)];
        return (copied, zeroed);
    }
}
