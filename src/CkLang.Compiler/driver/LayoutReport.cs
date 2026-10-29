using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;
using CkLang.Compiler.ToLir;
using CkLang.Compiler.ToMir;
using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// Prints layouts, one line per type:
/// `Person    size 80  align 8   name.len u8 @0, name.bytes @1 (14), age Int @16, addr Address @24 (52), 4 B tail padding`,
/// or `Shape     size 16  align 8   tag u8 @0, Shape::Circle @8 (8), Shape::Square @8 (8)` for a data type,
/// then one line per local, as `main.total: Int       size 8  align 8`, and one per function frame,
/// `fn main   size 64  align 8   main_values List&lt;Int, 2&gt; @0 (24), main_n Int @24, temporaries @32 (32)`. Every
/// type takes its id in the one type table the MIR builder builds, and every size and offset is the layout layer's
/// answer for that id; every name is printed as the source writes it.
/// </summary>
public sealed class LayoutReport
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
    private const string Tag = "tag";
    private const string FunctionLabel = "fn ";
    private const string InstanceJoiner = ".";
    private const string SlotJoiner = "_";
    private const string Temporaries = "temporaries";

    private readonly RecordSet _records;
    private readonly TypeTableBuilder _ids;
    private readonly TypeTable _types;
    private readonly Layouts _layouts;

    private LayoutReport(RecordSet records, TypeTableBuilder ids)
    {
        _records = records;
        _ids = ids;
        _types = ids.Table;
        _layouts = new Layouts(_types);
    }

    /// <summary>
    /// Every record, a data type's variants among them, every data type, every local and every function frame, or only
    /// the types, locals and functions named <paramref name="subject"/> when one is given. The frames are the lowering's
    /// into LIR of the MIR builder's functions, so `memory` refuses what the MIR builder refuses, into
    /// <paramref name="sink"/>, and answers null. They are built first: the builder reaches the instances of generic
    /// data the records list.
    /// </summary>
    public static IReadOnlyList<string>? Lines(CheckedProgram program, HirFn entry, string? subject, ErrorSink sink) =>
        Boundary.Run(sink, () => Report(program, entry, subject, sink));

    private static IReadOnlyList<string> Report(CheckedProgram program, HirFn entry, string? subject, ErrorSink sink)
    {
        var ids = new TypeTableBuilder(program.Records);
        var mir = SourceRule.Held(MirBuilder.Build(program, entry, ids, sink), sink);
        var frames = mir.Functions.Zip(LirBuilder.Frames(mir, sink)).Where(each => subject is null || each.First.Name.Name == subject).ToList();
        var records = program.Records.All.Where(record => subject is null || record.Type.Name == subject).Select(record => (record.Type.Name, (CkType)record.Type));
        var data = program.Records.Data.Where(union => subject is null || union.Type.Name == subject).Select(union => (union.Type.Name, (CkType)union.Type));
        var locals = program.Locals.Where(local => subject is null || local.Name.Text == subject || local.QualifiedName == subject).ToList();
        List<(string Label, CkType Type)> types = [.. records, .. data];
        foreach (var type in types.Select(each => each.Type).Concat(locals.Select(local => local.Type)))
        {
            ids.Of(type);
        }

        var report = new LayoutReport(program.Records, ids);
        return [.. types.Select(each => report.Line(each.Label, each.Type)),
            .. locals.Select(local => $"{local.QualifiedName}{LocalSeparator}{report.Line(local.Type.ToString(), local.Type)}"),
            .. frames.Select(each => report.Frame(each.First, each.Second))];
    }

    /// <summary>
    /// The frame of an instance of <paramref name="function"/>, counted from 1: each named slot as `function_name`, then
    /// the temporaries, the MIR builder's and the lowering's, which lie together after the names, as one span.
    /// </summary>
    private string Frame(MirFunction function, FrameLayout frame)
    {
        var name = function.Name.Name;
        var count = (function.Name.Instance ?? 0) + 1;
        var label = count == 1 ? name : $"{name}{InstanceJoiner}{Number(count)}";
        var named = function.Locals.Select((local, index) => (local, Offset: frame.Offsets[index])).Where(slot => slot.local.Name is not null)
            .Select(slot => SlotPart($"{name}{SlotJoiner}{slot.local.Name} {slot.local.Written} @{Number(slot.Offset)}", slot.local.Type));
        var temporaries = frame.Offsets.Where((_, index) => index >= function.Locals.Count || function.Locals[index].Name is null).ToList();
        IEnumerable<string> span = temporaries.Count == 0
            ? []
            : [$"{Temporaries} @{Number(temporaries.Min())} ({Number(frame.Size - temporaries.Min())})"];
        return Line($"{FunctionLabel}{label}", frame, named.Concat(span));
    }

    private string Line(string label, CkType type)
    {
        var layout = Of(type);
        return Line(label, layout, Parts(type, layout));
    }

    private static string Line(string label, TypeLayout layout, IEnumerable<string> parts)
    {
        var head = $"{label.PadRight(LabelWidth)}{LabelGap}size {Number(layout.Size)}  align {Number(layout.Alignment)}";
        var listed = parts.ToList();
        return listed.Count == 0 ? head : $"{head}{PartsGap}{string.Join(PartSeparator, listed)}";
    }

    private TypeLayout Of(CkType type) => _layouts.Of(_ids.Of(type));

    private string SlotPart(string at, TypeId type) =>
        _types[type].Scalar ? at : $"{at} ({Number(_layouts.Of(type).Size)})";

    private IEnumerable<string> Parts(CkType type, TypeLayout layout)
    {
        if (layout is RecordLayout record)
        {
            var fields = _records.Find((RecordType)type).Fields;
            return Padded(fields.Zip(record.Fields).SelectMany(field => FieldParts(field.First.Name, field.First.Type, field.Second)), record.TailPadding);
        }

        if (layout is DataLayout data)
        {
            return DataParts(_records.Find((DataType)type).Variants.Select(variant => variant.Type), data);
        }

        return layout is BoundedLayout bounded
            ? BoundedParts(string.Empty, 0, (ListType)type, bounded, string.Empty, [$"stride {Number(bounded.Stride)}"])
            : [];
    }

    /// <summary>The tag, then each variant at the one offset every variant takes.</summary>
    private IEnumerable<string> DataParts(IEnumerable<RecordType> variants, DataLayout data)
    {
        var at = $"@{Number(data.PayloadOffset)}";
        var parts = variants.Zip(data.Variants).Select(variant => $"{variant.First} {at} ({Number(_layouts.Of(variant.Second).Size)})");
        var tag = $"{Tag} {Count(data.TagPlace.Format.Bits)} @{Number(data.TagPlace.Offset)}";
        return Padded(parts.Prepend(tag), data.TailPadding);
    }

    private static IEnumerable<string> Padded(IEnumerable<string> parts, int padding) =>
        padding == 0 ? parts : parts.Append($"{Number(padding)} B tail padding");

    private IEnumerable<string> FieldParts(string name, CkType type, FieldLayout field)
    {
        var layout = _layouts.Of(field.Type);
        var prefix = $"{name}{Joiner}";
        if (layout is BoundedLayout bounded)
        {
            return BoundedParts(prefix, field.Offset, (ListType)type, bounded,
                $"({Number(bounded.Capacity)} x {Number(bounded.Stride)})", []);
        }

        return [SlotPart($"{name} {type} @{Number(field.Offset)}", field.Type)];
    }

    /// <summary>
    /// The live length, then the elements: a string's as its bytes and their count, any other list's as its items
    /// with <paramref name="itemsExtent"/> and then <paramref name="itemsAfter"/>.
    /// </summary>
    private static IEnumerable<string> BoundedParts(string prefix, int offset, ListType type, BoundedLayout bounded,
        string itemsExtent, IEnumerable<string> itemsAfter)
    {
        var length = $"{prefix}{Length} {Count(bounded.Length.Format.Bits)} @{Number(offset)}";
        var at = $"@{Number(offset + bounded.ItemsOffset)}";
        if (type.HoldsText)
        {
            return [length, $"{prefix}{Bytes} {at} ({Number(bounded.Capacity)})"];
        }

        var items = $"{prefix}{Items} {at}";
        return [length, itemsExtent.Length == 0 ? items : $"{items} {itemsExtent}", .. itemsAfter];
    }

    /// <summary>The unsigned integer of <paramref name="bits"/> bits that holds a count, as in `u8`.</summary>
    private static string Count(int bits) => $"{Unsigned}{Number(bits)}";

    private static string Number(int value) => value.ToString(CultureInfo.InvariantCulture);
}
