using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Layout;

/// <summary>
/// The owner's layout rules as arithmetic. Every field gets its natural alignment and keeps its source order; a
/// record's alignment is its most-aligned field's, and its size is rounded up to it. A bounded value stores one
/// occupancy bit per slot first, packed in the fewest bytes that hold them, then its elements inline. A data value or a
/// union value stores its tag first, in the narrowest unsigned integer that counts its cases, then its case. Each rule counts
/// in 64 bits the bytes of parts that each take at most the reach it is given, a 32-bit count, so no count overflows, and
/// lays out only what fits the reach.
/// </summary>
public static class LayoutRules
{
    /// <summary>The widths of a tag in bytes start at one, a u8, and double: u16, u32, u64.</summary>
    private const int NarrowestWidth = 1;

    private const int WidthGrowth = 2;

    public const int BitsPerByte = 8;

    /// <summary>The narrowest unsigned integer, in bytes, that holds every count up to <paramref name="most"/>.</summary>
    private static int CountWidth(int most)
    {
        var width = NarrowestWidth;
        while ((ulong)most >> (width * BitsPerByte) != 0)
        {
            width *= WidthGrowth;
        }

        return width;
    }

    /// <summary>The whole bytes that hold <paramref name="bits"/> bits.</summary>
    public static int BitBytes(int bits) => (bits + BitsPerByte - 1) / BitsPerByte;

    /// <summary>
    /// A scalar takes the whole bytes that hold the bits its Floor leaf declares, so a one-bit leaf still takes a
    /// byte, and it is aligned to its own size.
    /// </summary>
    public static ScalarLayout Scalar(int bits)
    {
        var bytes = BitBytes(bits);
        return new ScalarLayout(bytes, bytes);
    }

    /// <summary>
    /// The occupancy bits of <paramref name="capacity"/> slots, one each in as few bytes as hold them, then the slots
    /// of
    /// <paramref name="element"/> at its alignment; null when the list takes more than <paramref name="reach"/> bytes. The
    /// bits are bytes, so the list is aligned as its element is. The bytes it takes come with it.
    /// </summary>
    public static (BoundedLayout? Layout, long Bytes) Bounded(TypeLayout element, int capacity, int reach)
    {
        var bits = BitBytes(capacity);
        var alignment = element.Alignment;
        var items = AlignUp(bits, element.Alignment);
        var bytes = AlignUp(items + ((long)capacity * element.Size), alignment);
        return (bytes > reach ? null : new BoundedLayout((int)bytes, alignment, bits, (int)items, element.Size, capacity), bytes);
    }

    /// <summary>
    /// Places the fields one after another in source order, each at its own alignment; null when the record takes more
    /// than <paramref name="reach"/> bytes. The bytes it takes come with it.
    /// </summary>
    public static (RecordLayout? Layout, long Bytes) Record(IReadOnlyList<(TypeId Type, TypeLayout Layout)> fields, int reach)
    {
        var offsets = new List<long>();
        long end = 0;
        var alignment = NarrowestWidth;
        foreach (var (_, layout) in fields)
        {
            offsets.Add(Place(ref end, layout));
            alignment = Math.Max(alignment, layout.Alignment);
        }

        var bytes = AlignUp(end, alignment);
        return (bytes > reach ? null : new RecordLayout((int)bytes, alignment, [.. fields.Zip(offsets, (field, offset) => new FieldLayout(field.Type, (int)offset))], (int)(bytes - end)), bytes);
    }

    /// <summary>
    /// The tag, then every case, a data type's variant or a union's side, at one offset: the first after the tag at the
    /// widest case alignment. The size holds the largest case and is rounded up to the alignment, the tag's or the widest
    /// case's. Null when the value takes more than <paramref name="reach"/> bytes. The bytes it takes come with it.
    /// </summary>
    public static (DataLayout? Layout, long Bytes) Data(IReadOnlyList<(TypeId Case, TypeLayout Layout)> cases, int reach)
    {
        var width = CountWidth(cases.Count);
        var widest = cases.Max(each => each.Layout.Alignment);
        var payload = AlignUp(width, widest);
        var extent = cases.Max(each => each.Layout.Size);
        var end = payload + extent;
        var alignment = Math.Max(width, widest);
        var bytes = AlignUp(end, alignment);
        return (bytes > reach ? null : new DataLayout((int)bytes, alignment, width, (int)payload, extent, [.. cases.Select(each => each.Case)], (int)(bytes - end)), bytes);
    }

    /// <summary>
    /// Places a function's slots in its frame, each at its own alignment, after the outgoing area of
    /// <paramref name="outgoing"/> bytes at its base, which holds words: first every named slot in the order given, then
    /// every temporary in the order given, so the temporaries lie together after the names. A passed slot lies in its
    /// caller's frame and a slot in a register lives there, so neither takes a place. Slot i stays the slot given i-th.
    /// The frame's alignment is its most-aligned part's, and its size is rounded up to it. Null when the frame takes more
    /// than <paramref name="reach"/> bytes. The bytes it takes come with it.
    /// </summary>
    public static (FrameLayout? Layout, long Bytes) Frame(IReadOnlyList<(FrameSlot Kind, TypeLayout Layout)> slots, int outgoing, int reach)
    {
        long end = outgoing;
        var alignment = outgoing == 0 ? NarrowestWidth : Scalar(IntegerFormat.WordBits).Alignment;
        var placed = new long?[slots.Count];
        foreach (var kind in new[] { FrameSlot.Named, FrameSlot.Temporary })
        {
            for (var index = 0; index < slots.Count; index++)
            {
                var (slotKind, layout) = slots[index];
                if (slotKind == kind)
                {
                    placed[index] = Place(ref end, layout);
                    alignment = Math.Max(alignment, layout.Alignment);
                }
            }
        }

        var bytes = AlignUp(end, alignment);
        return (bytes > reach ? null : new FrameLayout((int)bytes, alignment, outgoing, [.. placed.Select(offset => (int?)offset)], [.. slots.Select(slot => slot.Layout.Size)]), bytes);
    }

    /// <summary>The offset of a slot placed at the next <paramref name="layout"/>-aligned offset from <paramref name="end"/>, which moves past it.</summary>
    private static long Place(ref long end, TypeLayout layout)
    {
        var offset = AlignUp(end, layout.Alignment);
        end = offset + layout.Size;
        return offset;
    }

    private static long AlignUp(long offset, int alignment) => (offset + alignment - 1) / alignment * alignment;
}
