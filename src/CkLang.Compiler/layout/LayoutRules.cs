using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;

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

    /// <summary>The narrowest unsigned integer, in bytes, that holds every count up to <paramref name="most"/>.</summary>
    private static int CountWidth(int most)
    {
        var width = NarrowestWidth;
        while ((ulong)most >> (width * Word.ByteBits) != 0)
        {
            width *= WidthGrowth;
        }

        return width;
    }

    /// <summary>The whole bytes that hold <paramref name="bits"/> bits.</summary>
    public static int BitBytes(int bits) => (bits + Word.ByteBits - 1) / Word.ByteBits;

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
    /// of <paramref name="element"/> at its alignment; null when the list takes more than <paramref name="reach"/>
    /// bytes. The bits are bytes, so the list is aligned as its element is. The bytes it takes come with it.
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
    /// Lays out the frame of a function whose slot i takes <c>slots[i]</c>, once the lowering into LIR has allocated its
    /// registers: the outgoing area of <paramref name="outgoing"/> bytes at its base, which holds words, then every slot
    /// that lives in memory, each at its own alignment. A slot of <paramref name="passed"/> lies in its caller's frame
    /// and a slot of <paramref name="registers"/> lives there, so neither takes a place. First come the slots the source
    /// names, <paramref name="locals"/>, in the order of their slots, then every other slot, one of
    /// <paramref name="temporaries"/>, in the order of its slot, so the temporaries lie together after the names. The
    /// frame's alignment is its most-aligned part's, and its size is rounded up to it. Null when the frame takes more than <paramref name="reach"/> bytes. The bytes it
    /// takes come with it.
    /// </summary>
    public static (IrFrame? Frame, long Bytes) Frame(IReadOnlyList<TypeLayout> slots, IReadOnlyList<IrLocal> locals, IReadOnlyList<IrTemporary> temporaries,
        IReadOnlyDictionary<IrSlot, int> passed, IReadOnlyDictionary<IrSlot, IrRegister> registers, int outgoing, int reach)
    {
        var named = locals.Select(local => local.Slot).ToHashSet();
        var inMemory = Enumerable.Range(0, slots.Count).Select(index => new IrSlot(index))
            .Where(slot => !passed.ContainsKey(slot) && !registers.ContainsKey(slot)).ToList();
        long end = outgoing;
        var alignment = NarrowestWidth;
        if (outgoing != 0)
        {
            alignment = Scalar(Word.Bits).Alignment;
        }

        var names = inMemory.Where(named.Contains);
        var others = inMemory.Where(slot => !named.Contains(slot));
        var placed = new long?[slots.Count];
        foreach (var slot in names.Concat(others))
        {
            var layout = slots[slot.Index];
            placed[slot.Index] = Place(ref end, layout);
            alignment = Math.Max(alignment, layout.Alignment);
        }

        var bytes = AlignUp(end, alignment);
        if (bytes > reach)
        {
            return (null, bytes);
        }

        IReadOnlyList<int?> offsets = [.. placed.Select(offset => (int?)offset)];
        return (new IrFrame((int)bytes, alignment, outgoing, offsets, passed, registers, locals, temporaries), bytes);
    }

    /// <summary>The offset of a slot placed at the next <paramref name="layout"/>-aligned offset from <paramref name="end"/>, which moves past it.</summary>
    private static long Place(ref long end, TypeLayout layout)
    {
        var offset = AlignUp(end, layout.Alignment);
        end = offset + layout.Size;
        return offset;
    }

    /// <summary>
    /// <paramref name="layout"/>, laid out on cache lines of its own, as a state lies: it starts on a line and
    /// fills its last one, so no other object shares a line with it.
    /// </summary>
    public static (int Size, int Alignment) Apart(TypeLayout layout)
    {
        var alignment = Math.Max(layout.Alignment, IrTarget.CacheLineBytes);
        var size = (int)AlignUp(layout.Size, alignment);
        return (size, alignment);
    }

    private static long AlignUp(long offset, int alignment) => (offset + alignment - 1) / alignment * alignment;
}
