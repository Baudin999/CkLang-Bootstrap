using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Ir;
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
/// `fn main   size 56  align 8   main_values List&lt;Int, 2&gt; @0 (24), main_n Int in rbx, temporaries @24 (32)`. Every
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
    private const string LambdaLabel = "lambda";
    private const string TraitJoiner = "::";
    private const string SlotJoiner = "_";
    private const string Temporaries = "temporaries";
    private const string Outgoing = "outgoing";
    private const string Incoming = "incoming";
    private const string InRegister = "in";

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
    /// builds. The frames and the stack are the lowering's into LIR of the MIR builder's functions, so `memory` refuses
    /// what the MIR builder and the lowering refuse, into <paramref name="sink"/>, and answers null. They are built
    /// first: the builder reaches the instances of generic data the records list.
    /// </summary>
    public static MemoryMap? Map(CheckedProgram program, HirFn entry, string? subject, ErrorSink sink) =>
        Boundary.Run(sink, () => Report(program, entry, subject, sink));

    private static MemoryMap Report(CheckedProgram program, HirFn entry, string? subject, ErrorSink sink)
    {
        var ids = new TypeTableBuilder(program.Records);
        var mir = SourceRule.Held(MirBuilder.Build(program, entry, ids, sink), sink);
        var (lir, laid) = LirBuilder.Lowered(mir, sink);
        var frames = mir.Functions.Select((function, index) => (Function: function, Laid: laid[index], Lowered: lir.Functions[index].Frame))
            .Where(each => subject is null || each.Function.Name.Name == subject).ToList();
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

        entries.AddRange(frames.Select(each => report.Frame(each.Function, each.Laid, each.Lowered)));
        return new MemoryMap(entries, report._held, Stack(mir, lir));
    }

    /// <summary>
    /// The stack the lowering into LIR counted for <paramref name="lir"/>, which the program reserves, each function
    /// labelled as <paramref name="mir"/> names it: the bytes each of its frames takes, the frames of it live at once
    /// and each other function it calls.
    /// </summary>
    private static MemoryStack Stack(MirProgram mir, IrProgram lir)
    {
        var stack = lir.Stack;
        IReadOnlyList<MemoryFunction> functions = [.. mir.Functions.Select((function, index) =>
            new MemoryFunction(Label(function), lir.Functions[index].Frame.StackBytes, stack.Functions[index].Frames, stack.Functions[index].Callees))];
        return new MemoryStack(functions, stack.Deepest[0], stack.Deepest, IrTarget.EntryBytes, IrTarget.RaiseBytes, stack.Bytes);
    }

    /// <summary>
    /// The label of a function, counted from 1 among the instances of its declaration: `fn first`, `fn first.2`; an
    /// impl's method under the trait its impl answers: `fn Area&lt;Rect&gt;::area`; an instance of a lambda, counted from 1
    /// among the instances of the lambdas the function it is written in holds: `fn main.lambda1`.
    /// </summary>
    private static string Label(MirFunction function)
    {
        var name = function.Name;
        var declared = name.Trait is { } trait ? $"{trait}{TraitJoiner}{name.Name}" : name.Name;
        if (name.Lambda is { } lambda)
        {
            return $"{FunctionLabel}{declared}{InstanceJoiner}{LambdaLabel}{Number(lambda + 1)}";
        }

        var count = (name.Instance ?? 0) + 1;
        return $"{FunctionLabel}{(count == 1 ? declared : $"{declared}{InstanceJoiner}{Number(count)}")}";
    }

    /// <summary>
    /// The frame of an instance of <paramref name="function"/>, as the lowering into LIR laid it out and
    /// <paramref name="lowered"/> holds it: its outgoing area, where its calls pass the words past the registers, at its
    /// base; each named slot as `function_name`, where it lives: at its offset in the frame, as `function_name Int @8`,
    /// or in its register, which takes no byte of the frame, as `function_name Int in rbx`; then the temporaries that
    /// live in the frame, the MIR builder's and the lowering's, which lie together after the names, as one span; then
    /// each parameter its caller passes on the stack, which lies in the caller's outgoing area, at its offset in the
    /// incoming area, as `function_name Int incoming @0`, or `incoming @0` for one the source does not name, followed by
    /// `in rbx` for one that lives in a register once it arrives.
    /// </summary>
    private MemoryEntry Frame(MirFunction function, FrameLayout frame, IrFrame lowered)
    {
        var name = function.Name.Name;
        IEnumerable<MemoryPart> outgoing = frame.Outgoing == 0
            ? []
            : [new($"{Outgoing} @0 ({Number(frame.Outgoing)})", new(MemorySlotKind.Outgoing, Outgoing, string.Empty, 0, frame.Outgoing, [], null))];
        var named = function.Locals.Select((local, index) => (local, Slot: new IrSlot(index), Offset: frame.Offsets[index], Extent: frame.Extents[index]))
            .Where(slot => slot.local.Name is not null && !lowered.Passed.ContainsKey(slot.Slot))
            .Select(slot => slot.Offset is { } offset
                ? SlotPart(MemorySlotKind.Field, $"{name}{SlotJoiner}{slot.local.Name}", slot.local.Written, offset, slot.local.Type,
                    slot.Extent, _held.ContainsKey(slot.local.Type) ? slot.local.Type : null)
                : new MemoryPart($"{name}{SlotJoiner}{slot.local.Name} {slot.local.Written} {In(lowered.Registers[slot.Slot])}", null));
        var temporaries = frame.Offsets.Where((_, index) => index >= function.Locals.Count || function.Locals[index].Name is null).OfType<int>().ToList();
        IEnumerable<MemoryPart> span = temporaries.Count == 0
            ? []
            : [new($"{Temporaries} @{Number(temporaries.Min())} ({Number(frame.Size - temporaries.Min())})",
                new(MemorySlotKind.Temporaries, Temporaries, string.Empty, temporaries.Min(), frame.Size - temporaries.Min(), [], null))];
        var incoming = lowered.Passed.OrderBy(passed => passed.Value).Select(passed =>
        {
            var arrives = $"{Incoming} @{Number(passed.Value)}{(lowered.Registers.TryGetValue(passed.Key, out var register) ? $" {In(register)}" : string.Empty)}";
            return new MemoryPart(function.Locals[passed.Key.Index] is { Name: { } local } declared
                ? $"{name}{SlotJoiner}{local} {declared.Written} {arrives}"
                : arrives, null);
        });
        var label = Label(function);
        return Entry(MemoryEntryKind.Frame, label, string.Empty, label, frame, [.. outgoing, .. named, .. span, .. incoming]);
    }

    /// <summary>Where a slot that lives in <paramref name="register"/> lives, as `in rbx`.</summary>
    private static string In(IrRegister register) => $"{InRegister} {register.ToString().ToLowerInvariant()}";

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
