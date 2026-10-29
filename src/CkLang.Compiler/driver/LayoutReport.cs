using CkLang.Compiler.Checker;
using CkLang.Compiler.Emitters.X86;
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
/// answer for that id; every name is printed as the source writes it. Each line is an entry of a <see cref="MemoryMap"/>,
/// whose parts carry the slots the line names, so `ckc memory --html` draws the same answers the lines print.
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
    private readonly Dictionary<TypeId, MemoryEntry> _held = [];

    private LayoutReport(RecordSet records, TypeTableBuilder ids)
    {
        _records = records;
        _ids = ids;
        _types = ids.Table;
        _layouts = new Layouts(_types);
    }

    /// <summary>
    /// Every record, a data type's variants among them, every data type, every local and every function frame, or only
    /// the types, locals and functions named <paramref name="subject"/> when one is given, and the stack every function
    /// builds. The frames are the lowering's into LIR of the MIR builder's functions, so `memory` refuses what the MIR
    /// builder refuses, into <paramref name="sink"/>, and answers null. They are built first: the builder reaches the
    /// instances of generic data the records list.
    /// </summary>
    public static MemoryMap? Map(CheckedProgram program, HirFn entry, string? subject, ErrorSink sink) =>
        Boundary.Run(sink, () => Report(program, entry, subject, sink));

    private static MemoryMap Report(CheckedProgram program, HirFn entry, string? subject, ErrorSink sink)
    {
        var ids = new TypeTableBuilder(program.Records);
        var mir = SourceRule.Held(MirBuilder.Build(program, entry, ids, sink), sink);
        var laid = LirBuilder.Lowered(mir, sink);
        var frames = mir.Functions.Zip(laid.Select(each => each.Frame)).Where(each => subject is null || each.First.Name.Name == subject).ToList();
        var records = program.Records.All.Where(record => subject is null || record.Type.Name == subject).Select(record => (record.Type.Name, (CkType)record.Type));
        var data = program.Records.Data.Where(union => subject is null || union.Type.Name == subject).Select(union => (union.Type.Name, (CkType)union.Type));
        var locals = program.Locals.Where(local => subject is null || local.Name.Text == subject || local.QualifiedName == subject).ToList();
        List<(string Label, CkType Type)> types = [.. records, .. data];
        foreach (var type in types.Select(each => each.Type).Concat(locals.Select(local => local.Type)))
        {
            ids.Of(type);
        }

        var report = new LayoutReport(program.Records, ids);
        List<MemoryEntry> entries = [.. types.Select(each => report.Entry(MemoryEntryKind.Type, each.Label, string.Empty, each.Label, each.Type)),
            .. locals.Select(local => report.Entry(MemoryEntryKind.Local, local.QualifiedName, $"{local.QualifiedName}{LocalSeparator}", local.Type.ToString(), local.Type))];
        foreach (var type in types.Select(each => each.Type).Concat(locals.Select(local => local.Type)))
        {
            report.Held(type);
        }

        entries.AddRange(frames.Select(each => report.Frame(each.First, each.Second)));
        return new MemoryMap(entries, report._held, Stack([.. mir.Functions.Select((function, index) => Function(function, index, FunctionFrame.StackBytes(laid[index].Function)))],
            mir.Entry.Index));
    }

    /// <summary>
    /// <paramref name="function"/>, the function at <paramref name="index"/>, on the stack: the bytes each of its frames
    /// takes, the frames of it live at once, N when it calls itself as a plain call and one else, and each other
    /// function it calls.
    /// </summary>
    private static MemoryFunction Function(MirFunction function, int index, int bytes)
    {
        var calls = function.Blocks.Select(block => block.Terminator).OfType<MirCall>().Select(call => call.Callee.Index).Distinct().ToList();
        var frames = calls.Contains(index) ? function.Levels ?? throw new InvalidOperationException(
            $"compiler bug: `{Label(function)}` calls itself, though it declares no `rec<N>`, which the checker requires") : 1;
        return new MemoryFunction(Label(function), bytes, frames, [.. calls.Where(callee => callee != index)]);
    }

    /// <summary>
    /// The stack <paramref name="functions"/> build from <paramref name="entry"/>: the chain of calls that takes the most
    /// bytes on the stack together, and every byte the program takes on it: what the entry takes, that chain, and the
    /// most a raise takes past it. A function that calls itself takes its frames in the chain together, and the checker
    /// refuses every cycle through two functions or more, so each chain ends.
    /// </summary>
    private static MemoryStack Stack(IReadOnlyList<MemoryFunction> functions, int entry)
    {
        var below = new (Int128 Bytes, int? Next)?[functions.Count];
        var walking = new bool[functions.Count];
        (Int128 Bytes, int? Next) Deepest(int index)
        {
            if (below[index] is { } known)
            {
                return known;
            }

            if (walking[index])
            {
                throw new InvalidOperationException($"compiler bug: `{functions[index].Label}` is called back, though the checker refuses every cycle through two functions or more");
            }

            walking[index] = true;
            (Int128 Bytes, int? Next) deepest = (0, null);
            foreach (var callee in functions[index].Calls)
            {
                var bytes = Deepest(callee).Bytes;
                if (deepest.Next is null || bytes > deepest.Bytes)
                {
                    deepest = (bytes, callee);
                }
            }

            return (below[index] = ((Int128)functions[index].Frames * functions[index].StackBytes + deepest.Bytes, deepest.Next)).Value;
        }

        var chain = new List<int>();
        for (int? at = entry; at is { } index; at = Deepest(index).Next)
        {
            chain.Add(index);
        }

        return new MemoryStack(functions, entry, chain, X86Emitter.EntryBytes, X86Emitter.RaiseBytes);
    }

    /// <summary>The label of a function, counted from 1 among the instances of its declaration: `fn first`, `fn first.2`.</summary>
    private static string Label(MirFunction function)
    {
        var count = (function.Name.Instance ?? 0) + 1;
        return $"{FunctionLabel}{(count == 1 ? function.Name.Name : $"{function.Name.Name}{InstanceJoiner}{Number(count)}")}";
    }

    /// <summary>
    /// The frame of an instance of <paramref name="function"/>: each named slot as `function_name`, then the
    /// temporaries, the MIR builder's and the lowering's, which lie together after the names, as one span.
    /// </summary>
    private MemoryEntry Frame(MirFunction function, FrameLayout frame)
    {
        var name = function.Name.Name;
        var named = function.Locals.Select((local, index) => (local, Offset: frame.Offsets[index], Extent: frame.Extents[index]))
            .Where(slot => slot.local.Name is not null)
            .Select(slot => SlotPart(MemorySlotKind.Field, $"{name}{SlotJoiner}{slot.local.Name}", slot.local.Written, slot.Offset, slot.local.Type, slot.Extent,
                _held.ContainsKey(slot.local.Type) ? slot.local.Type : null));
        var temporaries = frame.Offsets.Where((_, index) => index >= function.Locals.Count || function.Locals[index].Name is null).ToList();
        IEnumerable<MemoryPart> span = temporaries.Count == 0
            ? []
            : [new($"{Temporaries} @{Number(temporaries.Min())} ({Number(frame.Size - temporaries.Min())})",
                new(MemorySlotKind.Temporaries, Temporaries, string.Empty, temporaries.Min(), frame.Size - temporaries.Min(), [], null))];
        var label = Label(function);
        return Entry(MemoryEntryKind.Frame, label, string.Empty, label, frame, [.. named.Concat(span)]);
    }

    private MemoryEntry Entry(MemoryEntryKind kind, string label, string prefix, string written, CkType type)
    {
        var layout = Of(type);
        return Entry(kind, label, prefix, written, layout, [.. Parts(type, layout)]);
    }

    private static MemoryEntry Entry(MemoryEntryKind kind, string label, string prefix, string written, TypeLayout layout, IReadOnlyList<MemoryPart> parts)
    {
        var head = $"{written.PadRight(LabelWidth)}{LabelGap}size {Number(layout.Size)}  align {Number(layout.Alignment)}";
        var named = parts.Select(part => part.Text).OfType<string>().ToList();
        var line = named.Count == 0 ? head : $"{head}{PartsGap}{string.Join(PartSeparator, named)}";
        return new MemoryEntry(kind, label, layout.Size, layout.Alignment, parts, $"{prefix}{line}");
    }

    /// <summary>
    /// The id of <paramref name="type"/> when it is a record, a data type or a list, whose layout a reader steps into;
    /// its entry is laid out the first time, labelled as the type prints. Null for a scalar.
    /// </summary>
    private TypeId? Held(CkType type)
    {
        var id = _ids.Of(type);
        if (_types[id] is not (ConcreteRecord or ConcreteData or ConcreteList))
        {
            return null;
        }

        if (!_held.ContainsKey(id))
        {
            _held[id] = Entry(MemoryEntryKind.Type, type.ToString(), string.Empty, type.ToString(), type);
        }

        return id;
    }

    private TypeLayout Of(CkType type) => _layouts.Of(_ids.Of(type));

    /// <summary>A slot `name type @offset`, with the bytes its type takes when it is no scalar, drawn <paramref name="extent"/> bytes long.</summary>
    private MemoryPart SlotPart(MemorySlotKind kind, string name, string written, int offset, TypeId type, int extent, TypeId? holds)
    {
        var at = $"{name} {written} @{Number(offset)}";
        var text = _types[type].Scalar ? at : $"{at} ({Number(_layouts.Of(type).Size)})";
        return new MemoryPart(text, new MemorySlot(kind, name, written, offset, extent, [], holds));
    }

    private IEnumerable<MemoryPart> Parts(CkType type, TypeLayout layout)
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
            ? BoundedParts(string.Empty, 0, (ListType)type, bounded, string.Empty, [new($"stride {Number(bounded.Stride)}", null)], null)
            : [];
    }

    /// <summary>The tag, the payload, which the line does not name, then each variant at the one offset every variant takes.</summary>
    private IEnumerable<MemoryPart> DataParts(IEnumerable<RecordType> variants, DataLayout data)
    {
        var at = $"@{Number(data.PayloadOffset)}";
        var parts = variants.Zip(data.Variants).Select(variant =>
        {
            var size = _layouts.Of(variant.Second).Size;
            return new MemoryPart($"{variant.First} {at} ({Number(size)})",
                new(MemorySlotKind.Variant, variant.First.ToString(), variant.First.ToString(), data.PayloadOffset, size, [], Held(variant.First)));
        });
        var (offset, format) = data.TagPlace;
        var tag = new MemoryPart($"{Tag} {Count(format.Bits)} @{Number(offset)}",
            new(MemorySlotKind.Tag, Tag, Count(format.Bits), offset, data.TagWidth, [], null));
        var payload = new MemoryPart(null, new(MemorySlotKind.Payload, "payload", string.Empty, data.PayloadOffset, data.PayloadExtent, [], null));
        return Padded(parts.Prepend(payload).Prepend(tag), data.TailPadding);
    }

    private static IEnumerable<MemoryPart> Padded(IEnumerable<MemoryPart> parts, int padding) =>
        padding == 0 ? parts : parts.Append(new($"{Number(padding)} B tail padding", null));

    private IEnumerable<MemoryPart> FieldParts(string name, CkType type, FieldLayout field)
    {
        var layout = _layouts.Of(field.Type);
        if (layout is BoundedLayout bounded)
        {
            return BoundedParts($"{name}{Joiner}", field.Offset, (ListType)type, bounded,
                $"({Number(bounded.Capacity)} x {Number(bounded.Stride)})", [], Held(type));
        }

        return [SlotPart(MemorySlotKind.Field, name, type.ToString(), field.Offset, field.Type, layout.Size, Held(type))];
    }

    /// <summary>
    /// The live length, then the elements: a string's as its bytes and their count, any other list's as its items
    /// with <paramref name="itemsExtent"/> and then <paramref name="itemsAfter"/>. The length and a string's bytes step
    /// into <paramref name="whole"/>, the list they belong to, and the items into their element.
    /// </summary>
    private IEnumerable<MemoryPart> BoundedParts(string prefix, int offset, ListType type, BoundedLayout bounded,
        string itemsExtent, IEnumerable<MemoryPart> itemsAfter, TypeId? whole)
    {
        var (lengthOffset, format) = bounded.Length;
        var length = new MemoryPart($"{prefix}{Length} {Count(format.Bits)} @{Number(offset)}",
            new(MemorySlotKind.Length, $"{prefix}{Length}", Count(format.Bits), offset + lengthOffset, bounded.LengthExtent, [], whole));
        var start = offset + bounded.ItemsOffset;
        var at = $"@{Number(start)}";
        if (type.HoldsText)
        {
            return [length, new($"{prefix}{Bytes} {at} ({Number(bounded.Capacity)})",
                new(MemorySlotKind.Bytes, $"{prefix}{Bytes}", type.Element.ToString(), start, bounded.ItemsExtent, [], whole))];
        }

        var items = $"{prefix}{Items} {at}";
        var elements = Enumerable.Range(0, bounded.Capacity).Select(index => offset + bounded.ElementOffset(index)).ToList();
        return [length, new(itemsExtent.Length == 0 ? items : $"{items} {itemsExtent}",
            new(MemorySlotKind.Items, $"{prefix}{Items}", type.Element.ToString(), start, bounded.ItemsExtent, elements, Held(type.Element))), .. itemsAfter];
    }

    /// <summary>The unsigned integer of <paramref name="bits"/> bits that holds a count, as in `u8`.</summary>
    private static string Count(int bits) => $"{Unsigned}{Number(bits)}";

    private static string Number(int value) => value.ToString(CultureInfo.InvariantCulture);
}
