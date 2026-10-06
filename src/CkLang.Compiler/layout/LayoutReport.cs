using System.Globalization;
using CkLang.Compiler.Checker;

namespace CkLang.Compiler.Layout;

/// <summary>
/// Prints layouts, one line per type:
/// `Person    size 80  align 8   name.len u8 @0, name.bytes @1 (14), age Int @16, addr Address @24 (52), 4 B tail padding`.
/// </summary>
public sealed class LayoutReport(Layouts layouts)
{
    private const int LabelWidth = 8;
    private const string LabelGap = "  ";
    private const string PartsGap = "   ";
    private const string PartSeparator = ", ";
    private const string LocalSeparator = ": ";
    private const string Unsigned = "u";
    private const int BitsPerByte = 8;
    private const string Length = "len";
    private const string Bytes = "bytes";
    private const string Items = "items";
    private const string Joiner = ".";

    /// <summary>Every record, then every local, or only those named <paramref name="subject"/> when one is given.</summary>
    public IEnumerable<string> Lines(CheckedProgram program, string? subject)
    {
        var records = program.Records.All
            .Where(record => subject is null || record.Type.Name == subject)
            .Select(record => Line(record.Type.Name, record.Type));
        var locals = program.Locals
            .Where(local => subject is null || local.Name.Text == subject || local.QualifiedName == subject)
            .Select(local => $"{local.QualifiedName}{LocalSeparator}{Line(local.Type.ToString(), local.Type)}");
        return records.Concat(locals);
    }

    private string Line(string label, CkType type)
    {
        var layout = layouts.Of(type);
        var head = $"{label.PadRight(LabelWidth)}{LabelGap}size {Number(layout.Size)}  align {Number(layout.Alignment)}";
        var parts = Parts(type, layout).ToList();
        return parts.Count == 0 ? head : $"{head}{PartsGap}{string.Join(PartSeparator, parts)}";
    }

    private IEnumerable<string> Parts(CkType type, TypeLayout layout)
    {
        if (layout is RecordLayout record)
        {
            return RecordParts(record);
        }

        if (layout is not BoundedLayout bounded)
        {
            return [];
        }

        return type is StringType
            ? BoundedParts(string.Empty, 0, bounded, Bytes, $"({Number(bounded.Capacity)})")
            : BoundedParts(string.Empty, 0, bounded, Items, string.Empty).Append($"stride {Number(bounded.Stride)}");
    }

    private IEnumerable<string> RecordParts(RecordLayout record)
    {
        var parts = record.Fields.SelectMany(FieldParts);
        return record.TailPadding == 0 ? parts : parts.Append($"{Number(record.TailPadding)} B tail padding");
    }

    private IEnumerable<string> FieldParts(FieldLayout field)
    {
        var layout = layouts.Of(field.Type);
        var prefix = $"{field.Name}{Joiner}";
        if (layout is BoundedLayout bounded)
        {
            return field.Type is StringType
                ? BoundedParts(prefix, field.Offset, bounded, Bytes, $"({Number(bounded.Capacity)})")
                : BoundedParts(prefix, field.Offset, bounded, Items,
                    $"({Number(bounded.Capacity)} x {Number(bounded.Stride)})");
        }

        var at = $"{field.Name} {field.Type} @{Number(field.Offset)}";
        return [layout is RecordLayout ? $"{at} ({Number(layout.Size)})" : at];
    }

    private static IEnumerable<string> BoundedParts(string prefix, int offset, BoundedLayout bounded, string items,
        string extent)
    {
        var length = $"{prefix}{Length} {Unsigned}{Number(bounded.LengthWidth * BitsPerByte)} @{Number(offset)}";
        var start = $"{prefix}{items} @{Number(offset + bounded.ItemsOffset)}";
        return [length, extent.Length == 0 ? start : $"{start} {extent}"];
    }

    private static string Number(int value) => value.ToString(CultureInfo.InvariantCulture);
}
