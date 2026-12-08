using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.ToMir;
using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// Prints layouts, one line per type:
/// `Person    size 88  align 8   name.bits @0 (2), name.bytes @2 (14), age Int @16, addr Address @24 (58), 6 B tail padding`,
/// or `Shape     size 16  align 8   tag u8 @0, Shape::Circle @8 (8), Shape::Square @8 (8)` for a data type, and alike
/// for a union, each side in the order of its tags,
/// then one line per local, as `main.total: Int       size 8  align 8`, and one per function frame,
/// `fn main   size 56  align 8   main_values List&lt;Int, 2&gt; @0 (24), main_n Int in register, temporaries @24 (32)`. Every
/// type takes its id in the one type table the MIR builder builds, and every size and offset is the layout layer's
/// answer for that id; every name is printed as the source writes it. Each line is an entry of a <see cref="MemoryMap"/>,
/// whose parts carry the slots the line names, so `ckc memory --html` draws the same answers the lines print. Each actor
/// the config lists is a <see cref="MemoryActor"/> of the map, its fields and the ring of each receive laid out as their
/// types are.
/// </summary>
public sealed class LayoutReport
{
    private const int LabelWidth = 8;
    private const string LabelGap = "  ";
    private const string PartsGap = "   ";
    private const string PartSeparator = ", ";
    private const string LocalSeparator = ": ";
    private const string Unsigned = "u";
    private const string Bits = "bits";
    private const string Bytes = "bytes";
    private const string Items = "items";
    private const string Joiner = ".";
    private const string Tag = "tag";
    private const string FunctionLabel = "fn ";
    private const string ActorLabel = "actor ";
    private const string StoppedLabel = "stopped";
    private const string Temporaries = "temporaries";
    private const string Outgoing = "outgoing";
    private const string Incoming = "incoming";
    private const string InRegister = "in register";

    private readonly RecordSet _records;
    private readonly TypeTableBuilder _ids;
    private readonly TypeTable _types;
    private readonly Layouts _layouts;
    private readonly Dictionary<TypeId, MemoryEntry> _held = [];

    private LayoutReport(RecordSet records, TypeTableBuilder ids, ErrorSink sink)
    {
        _records = records;
        _ids = ids;
        _types = ids.Table;
        _layouts = new Layouts(_types, IrTarget.Reach, sink);
    }

    /// <summary>
    /// Every record, a data type's variants among them, every data type, every local and every function frame, or only
    /// the types, locals and functions named <paramref name="subject"/> when one is given, of <paramref name="project"/>,
    /// and the stack the run that starts at <paramref name="root"/>, one of its roots, builds. The frames and the stack
    /// are those of <paramref name="lowering"/>, the LIR the binary is emitted from, and every type takes its id in the
    /// table of its types. The map is null when a type it names lies past the reach, the refusal reported into the
    /// project's sink.
    /// </summary>
    public static MemoryMap? Map(CheckedProject project, Lowering lowering, HirFn root, string? subject)
    {
        var index = project.Roots.ToList().IndexOf(root);
        return Boundary.Run(project.Sink, () => Report(project.Program, project.Main, lowering, index, subject, project.Sink));
    }

    private static MemoryMap Report(CheckedProgram program, HirFn main, Lowering lowering, int root, string? subject, ErrorSink sink)
    {
        var (ids, lir) = lowering;
        var functions = lir.Functions.Where(function => subject is null || function.Name == subject).ToList();
        var records = program.Records.All.Where(record => subject is null || record.Type.ToString() == subject)
            .Select(record => (record.Type.ToString(), (CkType)record.Type, record.Declaration.Span.Id));
        var data = program.Records.Data.Where(union => subject is null || union.Type.ToString() == subject).Select(union => (union.Type.ToString(), (CkType)union.Type, union.Declaration.Id));
        var names = new FunctionNames(program.Hir, main);
        var locals = program.Locals.Select(local => (Label: $"{names.Of(local.Function, local.Lambda).Label}{Joiner}{local.Name.Text}", local.Name, local.Type,
                At: local.Declaration.Binding.Type.Id))
            .Where(local => subject is null || local.Name.Text == subject || local.Label == subject).ToList();
        List<(string Label, CkType Type, SourceId At)> types = [.. records, .. data];
        var states = program.Hir.Sources.SelectMany(file => file.Items).OfType<HirState>().ToList();
        var stored = states.SelectMany(state => state.Fields).Select(field => field.Stored.Value);
        foreach (var type in types.Select(each => each.Type).Concat(locals.Select(local => local.Type)).Concat(stored))
        {
            ids.Of(type);
        }

        var report = new LayoutReport(program.Records, ids, sink);
        List<MemoryEntry> entries = [.. types.Select(each => report.Entry(MemoryEntryKind.Type, each.Label, string.Empty, each.Label, each.Type, each.At)),
            .. locals.Select(local => report.Entry(MemoryEntryKind.Local, local.Label, $"{local.Label}{LocalSeparator}", local.Type.ToString(), local.Type, local.At))];
        foreach (var type in types.Select(each => each.Type).Concat(locals.Select(local => local.Type)))
        {
            report.Held(type);
        }

        entries.AddRange(functions.Select(report.Frame));
        var actors = subject is null ? states.Select(report.Actor).ToList() : [];
        return new MemoryMap(entries, report._held, Stack(lir, lir.Roots[root]), actors);
    }

    /// <summary>
    /// The stack the lowering into LIR counted for the run of <paramref name="lir"/> that starts at <paramref
    /// name="root"/>, which that run reserves: what the root's entry takes, the bytes each frame takes and the frames of
    /// it the deepest chain holds at once.
    /// </summary>
    private static MemoryStack Stack(IrProgram lir, IrRoot root)
    {
        var stack = root.Stack;
        IReadOnlyList<MemoryFunction> functions = [.. lir.Functions.Select((function, index) =>
            new MemoryFunction(Label(function), function.Frame.StackBytes, stack.Frames[index]))];
        return new MemoryStack(functions, stack.Deepest, root.Entry.Frame.StackBytes, IrTarget.CrtBytes, stack.Bytes);
    }

    /// <summary>
    /// The label of a function, its name's: `fn first`, `fn keep&lt;Point&gt;`, `fn count&lt;isOdd&gt;`,
    /// `fn Area&lt;Rect&gt;::area`, `fn main.lambda1`.
    /// </summary>
    private static string Label(IrFunction function) => $"{FunctionLabel}{function.Label}";

    /// <summary>
    /// The frame of <paramref name="function"/>, as the layout layer laid it out once the lowering into LIR allocated its
    /// registers: its outgoing area, where its calls pass the words past the registers, at its base; each local the
    /// source names, as `function_name`, where it lives: at its offset in the frame, as `function_name Int @8`, or in a
    /// register, which takes no byte of the frame, as `function_name Int in register`, a register the allocator chose
    /// and the line does not name; then the temporaries that live in the frame, the MIR builder's and the lowering's,
    /// which lie together after the names, as one span; then each parameter its caller passes on the stack, which lies
    /// in the caller's outgoing area, at its offset in the incoming area, as `function_name Int incoming @0`, or
    /// `incoming @0` for one the source does not name, followed by `in register` for one that lives in a register once
    /// it arrives.
    /// </summary>
    private MemoryEntry Frame(IrFunction function)
    {
        var frame = function.Frame;
        IEnumerable<MemoryPart> outgoing = frame.Outgoing == 0
            ? []
            : [new($"{Outgoing} @0 ({Number(frame.Outgoing)})", new(MemorySlotKind.Outgoing, Outgoing, string.Empty, 0, frame.Outgoing, [], null))];
        var named = new List<MemoryPart>();
        foreach (var local in frame.Locals)
        {
            if (frame.Passed.ContainsKey(local.Slot))
            {
                continue;
            }

            if (frame.Offsets[local.Slot.Index] is { } offset)
            {
                TypeId? holds = _held.ContainsKey(local.Type) ? local.Type : null;
                named.Add(SlotPart(MemorySlotKind.Field, local.Label, local.Written, offset, local.Type, local.Bytes, holds));
            }
            else
            {
                named.Add(new MemoryPart($"{local.Label} {local.Written} {InRegister}", null));
            }
        }

        var locals = frame.Locals.ToDictionary(local => local.Slot);
        var temporaries = frame.Offsets.Where((_, index) => !locals.ContainsKey(new IrSlot(index))).OfType<int>().ToList();
        IEnumerable<MemoryPart> span = temporaries.Count == 0
            ? []
            : [new($"{Temporaries} @{Number(temporaries.Min())} ({Number(frame.Bytes - temporaries.Min())})",
                new(MemorySlotKind.Temporaries, Temporaries, string.Empty, temporaries.Min(), frame.Bytes - temporaries.Min(), [], null))];
        var incoming = frame.Passed.OrderBy(passed => passed.Value).Select(passed =>
        {
            var arrives = $"{Incoming} @{Number(passed.Value)}{(frame.Registers.ContainsKey(passed.Key) ? $" {InRegister}" : string.Empty)}";
            return new MemoryPart(locals.TryGetValue(passed.Key, out var declared)
                ? $"{declared.Label} {declared.Written} {arrives}"
                : arrives, null);
        });
        var label = Label(function);
        return Entry(MemoryEntryKind.Frame, label, string.Empty, label, frame.Bytes, frame.Alignment, [.. outgoing, .. named, .. span, .. incoming]);
    }

    /// <summary>
    /// The actor whose state is <paramref name="state"/>, as the Supervisor registers it: the one object of the record
    /// the actor is, on cache lines of its own, as the layout layer lays it apart; each field at its offset, the ones the
    /// source writes and the one that marks it stopped, then the ring of each receive, its slots and the plex one holds.
    /// Every type it names is one a reader steps into.
    /// </summary>
    private MemoryActor Actor(HirState state)
    {
        var type = new RecordType(state.Record.Name.Text);
        var layout = (RecordLayout)Of(type);
        var (size, alignment) = _layouts.Apart(_ids.Of(type));
        var fields = new List<MemoryField>();
        var rings = new List<MemoryRing>();
        foreach (var (field, placed) in state.Fields.Zip(layout.Fields))
        {
            var held = field.Stored.Value;
            if (field.Role == StateFieldRole.Ring)
            {
                rings.Add(Ring((ListType)Stored(held), placed.Offset, (BoundedLayout)Of(held), Held(held)));
                continue;
            }

            fields.Add(new MemoryField(Shown(field), held.ToString(), placed.Offset, Of(held).Size, Held(held)));
        }

        return new MemoryActor($"{ActorLabel}{state.Name.Text}", size, alignment, fields, rings, size - layout.Size);
    }

    /// <summary>The name a reader knows <paramref name="field"/> by: the one its source writes, or `stopped` for the Supervisor's mark.</summary>
    private static string Shown(HirStateField field)
    {
        if (field.Role == StateFieldRole.Stopped)
        {
            return StoppedLabel;
        }

        return field.Name.Text;
    }

    /// <summary>
    /// The ring <paramref name="type"/>, laid out as <paramref name="layout"/> at <paramref name="offset"/> in its actor's
    /// object, known by the message its receive takes: each slot is the plex of one call, its message first, which a
    /// reader steps into.
    /// </summary>
    private MemoryRing Ring(ListType type, int offset, BoundedLayout layout, TypeId? list)
    {
        var (bitsOffset, bitsBytes) = layout.Bits;
        var elements = Enumerable.Range(0, layout.Capacity).Select(index => offset + layout.ElementOffset(index)).ToList();
        var slot = _records.Find((RecordType)Stored(type.Element));
        var message = slot.Fields[0].Type;
        return new MemoryRing(message.ToString(), Waits(slot), offset, layout.Size, layout.Capacity, layout.Stride, offset + bitsOffset, bitsBytes, elements,
            Held(type.Element), list);
    }

    /// <summary>
    /// Where a call that waits on an answer keeps itself in <paramref name="slot"/>, the plex of one call of a receive:
    /// its await point, the tag of its frame, and the locals its frame keeps, by their offsets in the slot; null for a
    /// receive that never awaits, whose slot holds no frame.
    /// </summary>
    private MemoryWait? Waits(CheckedRecord slot)
    {
        if (slot.IndexOf(ActorDesugaring.FrameField) is not { } index)
        {
            return null;
        }

        if (slot.IndexOf(ActorDesugaring.TicketField) is not { } held)
        {
            throw new InvalidOperationException($"compiler bug: the slot `{slot.Type}` holds a frame and no ticket");
        }

        var fields = ((RecordLayout)Of(slot.Type)).Fields;
        var ticket = fields[held];
        var frame = fields[index];
        var data = (DataLayout)_layouts.Of(frame.Type);
        return new MemoryWait(ticket.Offset, frame.Offset + DataLayout.TagOffset, frame.Offset + data.PayloadOffset, data.PayloadExtent);
    }

    /// <summary>The entry of <paramref name="type"/>, which the source writes at <paramref name="at"/>, where a type past the reach is refused.</summary>
    private MemoryEntry Entry(MemoryEntryKind kind, string label, string prefix, string written, CkType type, SourceId at) =>
        Entry(kind, label, prefix, written, type, _layouts.Of(_ids.Of(type), at));

    private MemoryEntry Entry(MemoryEntryKind kind, string label, string prefix, string written, CkType type, TypeLayout layout) =>
        Entry(kind, label, prefix, written, layout.Size, layout.Alignment, [.. Parts(type, layout)]);

    private static MemoryEntry Entry(MemoryEntryKind kind, string label, string prefix, string written, int size, int alignment, IReadOnlyList<MemoryPart> parts)
    {
        var head = $"{written.PadRight(LabelWidth)}{LabelGap}size {Number(size)}  align {Number(alignment)}";
        var named = parts.Select(part => part.Text).OfType<string>().ToList();
        var line = named.Count == 0 ? head : $"{head}{PartsGap}{string.Join(PartSeparator, named)}";
        return new MemoryEntry(kind, label, size, alignment, parts, $"{prefix}{line}");
    }

    /// <summary>
    /// The id of <paramref name="type"/> when it is a record, a data type or a list, whose layout a reader steps into;
    /// its entry is laid out the first time, labelled by what the type is, whichever alias named it first. Null for a
    /// scalar.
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
            var spelled = Substitution.Spelled(type);
            _held[id] = Entry(MemoryEntryKind.Type, spelled.ToString(), string.Empty, spelled.ToString(), spelled, Of(spelled));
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

    /// <summary>The type a newtype is stored as: its bytes are its representation's, however many newtypes wrap it.</summary>
    private static CkType Stored(CkType type) => type is DistinctType distinct ? Stored(distinct.Representation) : type;

    private IEnumerable<MemoryPart> Parts(CkType written, TypeLayout layout)
    {
        var type = Stored(written);
        if (layout is RecordLayout record && _types[_ids.Of(type)] is ConcreteRecord concrete)
        {
            return Padded(record.Fields.SelectMany((field, index) => FieldParts(concrete.Names[index], Written(type, concrete, index), field)), record.TailPadding);
        }

        if (layout is DataLayout data)
        {
            return DataParts(type is UnionType union ? union.Cases : _records.Find((DataType)type).Variants.Select(variant => (CkType)variant.Type), data);
        }

        return layout is BoundedLayout bounded
            ? BoundedParts(string.Empty, 0, (ListType)type, bounded, string.Empty, [new($"stride {Number(bounded.Stride)}", null)], null)
            : [];
    }

    /// <summary>
    /// The tag, the payload, which the line does not name, then each case, a variant or a side of a union in the order
    /// of its tags, at the one offset every case takes.
    /// </summary>
    private IEnumerable<MemoryPart> DataParts(IEnumerable<CkType> cases, DataLayout data)
    {
        var at = $"@{Number(data.PayloadOffset)}";
        var parts = cases.Zip(data.Cases).Select(variant =>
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

    /// <summary>
    /// The type field <paramref name="index"/> of <paramref name="record"/>, the concrete record of <paramref name="type"/>,
    /// is written as: as its declaration writes it, or, for a case of a frame, which the source declares without fields,
    /// as the local it keeps was typed.
    /// </summary>
    private CkType Written(CkType type, ConcreteRecord record, int index)
    {
        if (type is RecordType declared && _records.Find(declared).Fields is { } fields && index < fields.Count)
        {
            return fields[index].Type;
        }

        return _ids.Written(record.Fields[index])
            ?? throw new InvalidOperationException($"compiler bug: the field `{record.Names[index]}` of `{record.Name}` holds a type no source writes");
    }

    private IEnumerable<MemoryPart> FieldParts(string name, CkType type, FieldLayout field)
    {
        var layout = _layouts.Of(field.Type);
        if (layout is BoundedLayout bounded)
        {
            return BoundedParts($"{name}{Joiner}", field.Offset, (ListType)Stored(type), bounded,
                $"({Number(bounded.Capacity)} x {Number(bounded.Stride)})", [], Held(type));
        }

        return [SlotPart(MemorySlotKind.Field, name, type.ToString(), field.Offset, field.Type, layout.Size, Held(type))];
    }

    /// <summary>
    /// The occupancy bits and the bytes they take, then the elements: a string's as its bytes and their count, any
    /// other list's as its items with <paramref name="itemsExtent"/> and then <paramref name="itemsAfter"/>. The bits and
    /// a string's bytes step into <paramref name="whole"/>, the list they belong to, and the items into their element.
    /// </summary>
    private IEnumerable<MemoryPart> BoundedParts(string prefix, int offset, ListType type, BoundedLayout bounded,
        string itemsExtent, IEnumerable<MemoryPart> itemsAfter, TypeId? whole)
    {
        var (bitsOffset, bitsBytes) = bounded.Bits;
        var bits = new MemoryPart($"{prefix}{Bits} @{Number(offset + bitsOffset)} ({Number(bitsBytes)})",
            new(MemorySlotKind.Bits, $"{prefix}{Bits}", string.Empty, offset + bitsOffset, bitsBytes, [], whole));
        var start = offset + bounded.ItemsOffset;
        var at = $"@{Number(start)}";
        if (type.HoldsText)
        {
            return [bits, new($"{prefix}{Bytes} {at} ({Number(bounded.Capacity)})",
                new(MemorySlotKind.Bytes, $"{prefix}{Bytes}", type.Element.ToString(), start, bounded.ItemsExtent, [], whole))];
        }

        var items = $"{prefix}{Items} {at}";
        var elements = Enumerable.Range(0, bounded.Capacity).Select(index => offset + bounded.ElementOffset(index)).ToList();
        return [bits, new(itemsExtent.Length == 0 ? items : $"{items} {itemsExtent}",
            new(MemorySlotKind.Items, $"{prefix}{Items}", type.Element.ToString(), start, bounded.ItemsExtent, elements, Held(type.Element))), .. itemsAfter];
    }

    /// <summary>The unsigned integer of <paramref name="bits"/> bits that holds a count, as in `u8`.</summary>
    private static string Count(int bits) => $"{Unsigned}{Number(bits)}";

    private static string Number(int value) => value.ToString(CultureInfo.InvariantCulture);
}
