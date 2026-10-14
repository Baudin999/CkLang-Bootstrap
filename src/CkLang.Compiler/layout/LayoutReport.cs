using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;
using System.Globalization;

namespace CkLang.Compiler.Layout;

/// <summary>
/// Prints layouts, one line per type:
/// `Person    size 80  align 8   name.len u8 @0, name.bytes @1 (14), age Int @16, addr Address @24 (52), 4 B tail padding`,
/// or `Shape     size 16  align 8   tag u8 @0, Shape::Circle @8 (8), Shape::Square @8 (8)` for a data type,
/// then one line per function region, `fn main   size 976  align 8   people List&lt;Person, 12&gt; @0 (968), temporaries @968 (8)`,
/// and last the image, `image     size 976  align 8   main @0`.
/// </summary>
public sealed class LayoutReport(Layouts layouts)
{
    private const int LabelWidth = 8;
    private const string LabelGap = "  ";
    private const string PartsGap = "   ";
    private const string PartSeparator = ", ";
    private const string LocalSeparator = ": ";
    private const string Unsigned = "u";
    private const string Length = "len";
    private const string Bytes = "bytes";
    private const string Items = "items";
    private const string Joiner = ".";
    private const string FunctionLabel = "fn ";
    private const string ImageLabel = "image";
    private const string Temporaries = "temporaries";
    private const string Tag = "tag";

    /// <summary>
    /// Every record, a data type's variants among them, every data type, every local, every function's region and the
    /// image, or only the types, locals and functions named <paramref name="subject"/> when one is given.
    /// </summary>
    public IEnumerable<string> Lines(CheckedProgram program, ImageLayout image, string? subject)
    {
        var records = program.Records.All
            .Where(record => subject is null || record.Type.Name == subject)
            .Select(record => Line(record.Type.Name, record.Type));
        var data = program.Records.Data
            .Where(union => subject is null || union.Type.Name == subject)
            .Select(union => Line(union.Type.Name, union.Type));
        var locals = program.Locals
            .Where(local => subject is null || local.Name.Text == subject || local.QualifiedName == subject)
            .Select(local => Local(local.QualifiedName, program.StoredOf(local.Declaration.Binding)));
        var regions = image.Regions
            .Where(placed => subject is null || placed.Region.Function == subject)
            .Select(placed => Line($"{FunctionLabel}{placed.Region.Function}", placed.Region, RegionParts(placed.Region)));
        var whole = Line(ImageLabel, image, image.Regions.Select(placed => $"{placed.Region.Function} @{Number(placed.Offset)}"));
        return records.Concat(data).Concat(locals).Concat(regions).Concat(subject is null ? [whole] : []);
    }

    private string Local(string name, CkType type) => $"{name}{LocalSeparator}{Line(type.ToString(), type)}";

    private string Line(string label, CkType type)
    {
        var layout = layouts.Of(type);
        return Line(label, layout, Parts(type, layout));
    }

    private static string Line(string label, TypeLayout layout, IEnumerable<string> parts)
    {
        var head = $"{label.PadRight(LabelWidth)}{LabelGap}size {Number(layout.Size)}  align {Number(layout.Alignment)}";
        var listed = parts.ToList();
        return listed.Count == 0 ? head : $"{head}{PartsGap}{string.Join(PartSeparator, listed)}";
    }

    /// <summary>Each named local at its offset in the region, then the temporaries lowering made, as one span.</summary>
    private IEnumerable<string> RegionParts(RegionLayout region)
    {
        var named = region.Slots.Where(slot => slot.Name is not null)
            .Select(slot => SlotPart($"{slot.Name} {slot.Type} @{Number(slot.Offset)}", slot.Type));
        var temporaries = region.Size - region.TemporariesOffset;
        return temporaries == 0
            ? named
            : named.Append($"{Temporaries} @{Number(region.TemporariesOffset)} ({Number(temporaries)})");
    }

    private string SlotPart(string at, CkType type) =>
        layouts.IsScalar(type) ? at : $"{at} ({Number(layouts.Of(type).Size)})";

    private IEnumerable<string> Parts(CkType type, TypeLayout layout)
    {
        if (layout is RecordLayout record)
        {
            return Padded(record.Fields.SelectMany(field => FieldParts(field)), record.TailPadding);
        }

        if (layout is DataLayout data)
        {
            return DataParts(data);
        }

        return layout is BoundedLayout bounded
            ? BoundedParts(string.Empty, 0, (ListType)type, bounded, string.Empty, [$"stride {Number(bounded.Stride)}"])
            : [];
    }

    /// <summary>The tag, then each variant at the one offset every variant takes.</summary>
    private IEnumerable<string> DataParts(DataLayout data)
    {
        var at = $"@{Number(data.PayloadOffset)}";
        var variants = data.Variants.Select(variant => $"{variant} {at} ({Number(layouts.Of(variant).Size)})");
        var tag = $"{Tag} {Count(data.TagWidth)} @{Number(DataLayout.TagOffset)}";
        return Padded(variants.Prepend(tag), data.TailPadding);
    }

    private static IEnumerable<string> Padded(IEnumerable<string> parts, int padding) =>
        padding == 0 ? parts : parts.Append($"{Number(padding)} B tail padding");

    private IEnumerable<string> FieldParts(FieldLayout field)
    {
        var layout = layouts.Of(field.Type);
        var prefix = $"{field.Name}{Joiner}";
        if (layout is BoundedLayout bounded)
        {
            return BoundedParts(prefix, field.Offset, (ListType)field.Type, bounded,
                $"({Number(bounded.Capacity)} x {Number(bounded.Stride)})", []);
        }

        return [SlotPart($"{field.Name} {field.Type} @{Number(field.Offset)}", field.Type)];
    }

    /// <summary>
    /// The live length, then the elements: a string's as its bytes and their count, any other list's as its items
    /// with <paramref name="itemsExtent"/> and then <paramref name="itemsAfter"/>.
    /// </summary>
    private static IEnumerable<string> BoundedParts(string prefix, int offset, ListType type, BoundedLayout bounded,
        string itemsExtent, IEnumerable<string> itemsAfter)
    {
        var length = $"{prefix}{Length} {Count(bounded.LengthWidth)} @{Number(offset)}";
        var at = $"@{Number(offset + bounded.ItemsOffset)}";
        if (type.HoldsText)
        {
            return [length, $"{prefix}{Bytes} {at} ({Number(bounded.Capacity)})"];
        }

        var items = $"{prefix}{Items} {at}";
        return [length, itemsExtent.Length == 0 ? items : $"{items} {itemsExtent}", .. itemsAfter];
    }

    /// <summary>The unsigned integer of <paramref name="width"/> bytes that holds a count, as in `u8`.</summary>
    private static string Count(int width) => $"{Unsigned}{Number(width * LayoutRules.BitsPerByte)}";

    private static string Number(int value) => value.ToString(CultureInfo.InvariantCulture);
}
