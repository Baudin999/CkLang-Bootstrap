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

    private static int AlignUp(int offset, int alignment) => (offset + alignment - 1) / alignment * alignment;
}
