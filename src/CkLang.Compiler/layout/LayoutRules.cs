using CkLang.Compiler.Checker;

namespace CkLang.Compiler.Layout;

/// <summary>
/// The owner's layout rules as arithmetic. Every field gets its natural alignment and keeps its source order; a
/// record's alignment is its most-aligned field's, and its size is rounded up to it. A bounded value stores its live
/// length first, in the narrowest unsigned integer that holds its capacity, then its elements inline.
/// </summary>
public static class LayoutRules
{
    /// <summary>The length widths in bytes start at one, a u8, and double: u16, u32, u64.</summary>
    private const int NarrowestWidth = 1;

    private const int WidthGrowth = 2;

    private const int BitsPerByte = 8;

    /// <summary>The narrowest unsigned integer, in bytes, that holds every length up to the capacity.</summary>
    public static int LengthWidth(int capacity)
    {
        var width = NarrowestWidth;
        while ((ulong)capacity >> (width * BitsPerByte) != 0)
        {
            width *= WidthGrowth;
        }

        return width;
    }

    /// <summary>
    /// A scalar takes the whole bytes that hold the bits its Floor leaf declares, so a one-bit leaf still takes a
    /// byte, and it is aligned to its own size.
    /// </summary>
    public static TypeLayout Scalar(int bits)
    {
        var bytes = (bits + BitsPerByte - 1) / BitsPerByte;
        return new TypeLayout(bytes, bytes);
    }

    public static BoundedLayout Bounded(TypeLayout element, int capacity)
    {
        var width = LengthWidth(capacity);
        var alignment = Math.Max(width, element.Alignment);
        var items = AlignUp(width, element.Alignment);
        return new BoundedLayout(AlignUp(items + (capacity * element.Size), alignment), alignment, width, items,
            element.Size, capacity);
    }

    /// <summary>Places the fields one after another in source order, each at its own alignment.</summary>
    public static RecordLayout Record(IReadOnlyList<(RecordField Field, TypeLayout Layout)> fields)
    {
        var placed = new List<FieldLayout>();
        var end = 0;
        var alignment = NarrowestWidth;
        foreach (var (field, layout) in fields)
        {
            var offset = AlignUp(end, layout.Alignment);
            placed.Add(new FieldLayout(field.Name, field.Type, offset));
            end = offset + layout.Size;
            alignment = Math.Max(alignment, layout.Alignment);
        }

        var size = AlignUp(end, alignment);
        return new RecordLayout(size, alignment, placed, size - end);
    }

    /// <summary>
    /// Places a function's slots in its region: the named locals first, in the order lowering met them, then the
    /// temporaries, each at its own alignment. The region's alignment is its most-aligned slot's.
    /// </summary>
    public static RegionLayout Region(string function, IReadOnlyList<(RegionSlot Slot, TypeLayout Layout)> slots)
    {
        var offsets = new int[slots.Count];
        var end = 0;
        var alignment = NarrowestWidth;
        var order = slots.Select((slot, index) => (slot.Slot, slot.Layout, Index: index))
            .OrderBy(slot => slot.Slot.Name is null).ToList();
        var temporaries = -1;
        foreach (var (slot, layout, index) in order)
        {
            offsets[index] = AlignUp(end, layout.Alignment);
            temporaries = slot.Name is null && temporaries < 0 ? offsets[index] : temporaries;
            end = offsets[index] + layout.Size;
            alignment = Math.Max(alignment, layout.Alignment);
        }

        var placed = slots.Select((slot, index) => new PlacedSlot(slot.Slot.Name, slot.Slot.Type, offsets[index])).ToList();
        var size = AlignUp(end, alignment);
        return new RegionLayout(function, size, alignment, placed, temporaries < 0 ? size : temporaries);
    }

    /// <summary>
    /// Places every region in the image, one after another, each at its own alignment. A function has one region. A
    /// bounded `rec&lt;N&gt;` function will need N+1 copies of its region; this is where they would be placed.
    /// </summary>
    public static ImageLayout Image(IReadOnlyList<RegionLayout> regions)
    {
        var placed = new List<PlacedRegion>();
        var end = 0;
        var alignment = NarrowestWidth;
        foreach (var region in regions)
        {
            var offset = AlignUp(end, region.Alignment);
            placed.Add(new PlacedRegion(region, offset));
            end = offset + region.Size;
            alignment = Math.Max(alignment, region.Alignment);
        }

        return new ImageLayout(AlignUp(end, alignment), alignment, placed);
    }

    private static int AlignUp(int offset, int alignment) => (offset + alignment - 1) / alignment * alignment;
}
