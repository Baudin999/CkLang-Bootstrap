using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Layout;

/// <summary>
/// The owner's layout rules as arithmetic. Every field gets its natural alignment and keeps its source order; a
/// record's alignment is its most-aligned field's, and its size is rounded up to it. A bounded value stores its live
/// length first, in the narrowest unsigned integer that holds its capacity, then its elements inline. A data value
/// stores its tag first, in the narrowest unsigned integer that counts its variants, then its variant.
/// </summary>
public static class LayoutRules
{
    /// <summary>The widths of a length or a tag in bytes start at one, a u8, and double: u16, u32, u64.</summary>
    private const int NarrowestWidth = 1;

    private const int WidthGrowth = 2;

    public const int BitsPerByte = 8;

    /// <summary>The narrowest unsigned integer, in bytes, that holds every count up to <paramref name="most"/>.</summary>
    public static int CountWidth(int most)
    {
        var width = NarrowestWidth;
        while ((ulong)most >> (width * BitsPerByte) != 0)
        {
            width *= WidthGrowth;
        }

        return width;
    }

    /// <summary>
    /// A scalar takes the whole bytes that hold the bits its Floor leaf declares, so a one-bit leaf still takes a
    /// byte, and it is aligned to its own size.
    /// </summary>
    public static ScalarLayout Scalar(int bits)
    {
        var bytes = (bits + BitsPerByte - 1) / BitsPerByte;
        return new ScalarLayout(bytes, bytes);
    }

    public static BoundedLayout Bounded(TypeLayout element, int capacity)
    {
        var width = CountWidth(capacity);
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
    /// The tag, then every variant at one offset: the first after the tag at the widest variant alignment. The size holds
    /// the largest variant and is rounded up to the alignment, the tag's or the widest variant's.
    /// </summary>
    public static DataLayout Data(IReadOnlyList<(RecordType Variant, TypeLayout Layout)> variants)
    {
        var width = CountWidth(variants.Count);
        var widest = variants.Max(variant => variant.Layout.Alignment);
        var payload = AlignUp(width, widest);
        var end = payload + variants.Max(variant => variant.Layout.Size);
        var alignment = Math.Max(width, widest);
        var size = AlignUp(end, alignment);
        return new DataLayout(size, alignment, width, payload, [.. variants.Select(variant => variant.Variant)], size - end);
    }

    /// <summary>
    /// Places a function's slots in its region: the named locals first, each its own slot in the order lowering met
    /// them, then the temporaries, each at its own alignment. A temporary takes the slot of an earlier one of the same
    /// size and alignment that died before it was born, so temporaries whose lives do not overlap share. The region's
    /// alignment is its most-aligned slot's.
    /// </summary>
    public static RegionLayout Region(string function, IReadOnlyList<(RegionSlot Slot, TypeLayout Layout)> slots)
    {
        var offsets = new int[slots.Count];
        var end = 0;
        var alignment = NarrowestWidth;
        foreach (var index in Enumerable.Range(0, slots.Count).Where(index => slots[index].Slot.Name is not null))
        {
            offsets[index] = Place(ref end, slots[index].Layout);
            alignment = Math.Max(alignment, slots[index].Layout.Alignment);
        }

        var shared = new List<(int Offset, TypeLayout Layout, int Dies)>();
        foreach (var index in Enumerable.Range(0, slots.Count).Where(index => slots[index].Slot.Name is null))
        {
            var (slot, layout) = slots[index];
            var free = shared.FindIndex(taken => taken.Dies < slot.Born && Same(taken.Layout, layout));
            if (free < 0)
            {
                shared.Add((Place(ref end, layout), layout, slot.Dies));
                free = shared.Count - 1;
            }

            shared[free] = shared[free] with { Dies = slot.Dies };
            offsets[index] = shared[free].Offset;
            alignment = Math.Max(alignment, layout.Alignment);
        }

        var placed = slots.Select((slot, index) => new PlacedSlot(slot.Slot.Name, slot.Slot.Type, offsets[index])).ToList();
        var size = AlignUp(end, alignment);
        return new RegionLayout(function, size, alignment, placed, shared.Count == 0 ? size : shared[0].Offset);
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

    /// <summary>The offset of a slot placed at the next <paramref name="layout"/>-aligned offset from <paramref name="end"/>, which moves past it.</summary>
    private static int Place(ref int end, TypeLayout layout)
    {
        var offset = AlignUp(end, layout.Alignment);
        end = offset + layout.Size;
        return offset;
    }

    private static bool Same(TypeLayout left, TypeLayout right) => left.Size == right.Size && left.Alignment == right.Alignment;

    private static int AlignUp(int offset, int alignment) => (offset + alignment - 1) / alignment * alignment;
}
