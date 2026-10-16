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
    /// Places a function's slots in its frame, one after another in the order given, each at its own alignment. The
    /// frame's alignment is its most-aligned slot's, and its size is rounded up to it.
    /// </summary>
    public static FrameLayout Frame(IReadOnlyList<(string? Name, CkType Type, TypeLayout Layout)> slots)
    {
        var end = 0;
        var alignment = NarrowestWidth;
        var placed = new List<PlacedSlot>();
        foreach (var (name, type, layout) in slots)
        {
            placed.Add(new PlacedSlot(name, type, Place(ref end, layout)));
            alignment = Math.Max(alignment, layout.Alignment);
        }

        return new FrameLayout(AlignUp(end, alignment), alignment, placed);
    }

    /// <summary>
    /// The bytes a function reserves for <paramref name="frame"/> below the <paramref name="pushed"/> bytes its call
    /// pushed, the fewest that hold the frame and leave the stack at <paramref name="stackAlignment"/>, as it was before
    /// the call.
    /// </summary>
    public static int Reserved(FrameLayout frame, int pushed, int stackAlignment) =>
        AlignUp(frame.Size + pushed, stackAlignment) - pushed;

    /// <summary>The offset of a slot placed at the next <paramref name="layout"/>-aligned offset from <paramref name="end"/>, which moves past it.</summary>
    private static int Place(ref int end, TypeLayout layout)
    {
        var offset = AlignUp(end, layout.Alignment);
        end = offset + layout.Size;
        return offset;
    }

    private static int AlignUp(int offset, int alignment) => (offset + alignment - 1) / alignment * alignment;
}
