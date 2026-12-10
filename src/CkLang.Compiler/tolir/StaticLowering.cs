using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Lowers the static objects of a program into the bytes they hold: each scalar at the offset the layout layer gives
/// it, a list's occupancy bits as the layout writes them, the empty ones too, and each element at its slot, a record's
/// fields at their offsets. Every byte that no run names is 0, the padding and the slots past the elements included, and
/// is no value of the program's: only a run is.
/// </summary>
public sealed class StaticLowering
{
    private const string Stem = ".Lck_static_";

    private readonly Layouts _layouts;
    private readonly List<IrStaticRun> _runs = [];

    private StaticLowering(Layouts layouts)
    {
        _layouts = layouts;
    }

    /// <summary>The label of the object <paramref name="id"/>.</summary>
    public static string Symbol(MirStaticId id) => Stem + id.Index.ToString(CultureInfo.InvariantCulture);

    /// <summary>The objects <paramref name="statics"/>, object i at the label <see cref="Symbol"/> names for it.</summary>
    public static IReadOnlyList<IrStatic> Of(IReadOnlyList<MirStatic> statics, Layouts layouts)
    {
        var lowered = new List<IrStatic>();
        for (var index = 0; index < statics.Count; index++)
        {
            var symbol = Symbol(new MirStaticId(index));
            lowered.Add(new StaticLowering(layouts).Object(symbol, statics[index]));
        }

        return lowered;
    }

    private IrStatic Object(string symbol, MirStatic data)
    {
        var layout = _layouts.Of(data.Type);
        Place(data.Value, 0);
        var (size, alignment) = (layout.Size, layout.Alignment);
        if (data.State is not null)
        {
            (size, alignment) = _layouts.Apart(data.Type);
        }

        return new IrStatic(symbol, size, alignment, [.. _runs.OrderBy(run => run.Offset)], data.State);
    }

    /// <summary>The runs of <paramref name="value"/>, which lies at <paramref name="at"/> bytes from the start of the object.</summary>
    private void Place(MirStaticValue value, int at)
    {
        if (value is MirStaticScalar scalar)
        {
            _runs.Add(new IrStaticRun(at, _layouts.Of(scalar.Type).Size, Bits(scalar.Value, _layouts.Stored(scalar.Type))));
            return;
        }

        if (value is MirStaticData data)
        {
            var layout = (DataLayout)_layouts.Of(data.Type);
            _runs.Add(new IrStaticRun(at + layout.TagPlace.Offset, layout.TagWidth, (ulong)data.Tag));
            return;
        }

        if (value is MirStaticList list)
        {
            Elements(list, (BoundedLayout)_layouts.Of(list.Type), at);
            return;
        }

        var record = (MirStaticRecord)value;
        var fields = ((RecordLayout)_layouts.Of(record.Type)).Fields;
        for (var index = 0; index < record.Fields.Count; index++)
        {
            Place(record.Fields[index], at + fields[index].Offset);
        }
    }

    private void Elements(MirStaticList list, BoundedLayout layout, int at)
    {
        foreach (var (offset, format, value) in layout.Filled(list.Elements.Count))
        {
            _runs.Add(new IrStaticRun(at + offset, format.Bits / Word.ByteBits, value));
        }

        var (emptied, bytes) = layout.Emptied(list.Elements.Count);
        foreach (var (offset, bits) in Word.Runs(bytes))
        {
            _runs.Add(new IrStaticRun(at + emptied + offset, bits / Word.ByteBits, 0));
        }

        for (var index = 0; index < list.Elements.Count; index++)
        {
            Place(list.Elements[index], at + layout.ElementOffset(index));
        }
    }

    /// <summary>The low bits of <paramref name="value"/> that <paramref name="format"/> holds, as the unsigned number its bytes read.</summary>
    private static ulong Bits(Int128 value, IntegerFormat format) => unchecked((ulong)(value & ((Int128.One << format.Bits) - 1)));
}
