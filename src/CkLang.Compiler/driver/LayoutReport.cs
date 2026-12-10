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
/// `fn main   size 8  align 8   main_n Int in register, temporary Int @0 from Main.ck:4:9`, with its call stack,
/// `calls     184 B   fn first 56, fn second 72, fn third 56`.
/// Every type takes its id in the one type table the MIR builder builds, and every size and offset is the layout layer's
/// answer for that id; every name is printed as the source writes it. Each line is an entry of a <see cref="MemoryMap"/>,
/// whose parts carry the slots the line names, so `ckc memory --html` draws the same answers the lines print. Each actor
/// the config lists is a <see cref="MemoryActor"/> of the map, its fields, its mailboxes among them, laid out as their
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
    private const string Temporary = "temporary";
    private const string From = "from";
    private const string LoweredFrom = "lowered from";
    private const string Outgoing = "outgoing";
    private const string Incoming = "incoming";
    private const string InRegister = "in register";

    private readonly RecordSet _records;
    private readonly TypeTableBuilder _ids;
    private readonly TypeTable _types;
    private readonly Layouts _layouts;
    private readonly ErrorSink _sink;
    private readonly Dictionary<TypeId, MemoryEntry> _held = [];

    private LayoutReport(RecordSet records, TypeTableBuilder ids, ErrorSink sink)
    {
        _records = records;
        _ids = ids;
        _types = ids.Table;
        _layouts = new Layouts(_types, IrTarget.Reach, sink);
        _sink = sink;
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
        return Boundary.Run(project.Sink, () => Report(project.Program, project.Project.Functions, lowering, index, subject, project.Sink));
    }

    private static MemoryMap Report(CheckedProgram program, FunctionNames names, Lowering lowering, int root, string? subject, ErrorSink sink)
    {
        var (ids, lir) = lowering;
        var functions = lir.Functions.Where(function => subject is null || function.Name == subject).ToList();
        var records = program.Records.All.Where(record => subject is null || record.Type.ToString() == subject)
            .Select(record => (record.Type.ToString(), (CkType)record.Type, record.Declaration.Span.Id));
        var data = program.Records.Data.Where(union => subject is null || union.Type.ToString() == subject).Select(union => (union.Type.ToString(), (CkType)union.Type, union.Declaration.Id));
        var locals = program.Locals.Select(local => (Label: $"{names.Of(local.Function, local.Lambda).Label}{Joiner}{local.Name.Text}", local.Name, local.Type,
                At: LocalName.Of(local.Declaration.Binding).WrittenAt))
            .Where(local => subject is null || local.Name.Text == subject || local.Label == subject).ToList();
        List<(string Label, CkType Type, SourceId At)> types = [.. records, .. data];
        var states = program.Hir.Sources.SelectMany(file => file.Items).OfType<HirState>().ToList();
        var stored = states.SelectMany(state => state.Fields).Select(field => field.Stored.Value);
        foreach (var type in types.Select(each => each.Type).Concat(locals.Select(local => local.Type)).Concat(stored))
        {
            ids.Of(type);
        }

        var report = new LayoutReport(program.Records, ids, sink);
        List<MemoryEntry> entries = [.. types.Select(each => report.Entry(MemoryEntryKind.Type, each.Label, string.Empty, each.Label, each.Type, each.At) with { Declared = each.At }),
            .. locals.Select(local => report.Entry(MemoryEntryKind.Local, local.Label, $"{local.Label}{LocalSeparator}", local.Type.ToString(), local.Type, local.At))];
        foreach (var type in types.Select(each => each.Type).Concat(locals.Select(local => local.Type)))
        {
            report.Held(type);
        }

        entries.AddRange(functions.Select(function => report.Frame(lir, function)));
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
        var deepest = root.Stack.Deepest;
        var frames = new long[lir.Functions.Count];
        for (var place = 0; place < deepest.Functions.Count; place++)
        {
            frames[deepest.Functions[place]] = deepest.Frames[place];
        }

        IReadOnlyList<MemoryFunction> functions = [.. lir.Functions.Select((function, index) =>
            new MemoryFunction(Label(function), function.Frame.StackBytes, frames[index]))];
        return new MemoryStack(functions, deepest.Functions, root.Entry.Frame.StackBytes, IrTarget.CrtBytes, root.Stack.Bytes);
    }

    /// <summary>
    /// The call stack of a function, <paramref name="chain"/>, the deepest chain down from a call that enters it, each
    /// of its functions, of <paramref name="lir"/>, with the bytes a call to it takes and its frames on the chain; null
    /// when the function counts no chain of its own.
    /// </summary>
    private static MemoryChain? Calls(IrProgram lir, IrChain? chain)
    {
        if (chain is null)
        {
            return null;
        }

        IReadOnlyList<MemoryFunction> functions = [.. chain.Functions.Select((index, place) =>
            new MemoryFunction(Label(lir.Functions[index]), lir.Functions[index].Frame.StackBytes, chain.Frames[place]))];
        return new MemoryChain(functions, chain.Bytes);
    }

    /// <summary>
    /// The label of a function, its name's: `fn first`, `fn keep&lt;Point&gt;`, `fn count&lt;isOdd&gt;`,
    /// `fn Area&lt;Rect&gt;::area`, `fn main.lambda1`.
    /// </summary>
    private static string Label(IrFunction function) => $"{FunctionLabel}{function.Label}";

    /// <summary>
    /// The frame of <paramref name="function"/>, as the layout layer laid it out once the lowering into LIR allocated
    /// its registers: its outgoing area, where its calls pass the words past the registers, at its base; each local the
    /// source names, as `function_name`, where it lives: at its offset in the frame, as `function_name Int @8`, or in a
    /// register, which takes no byte of the frame, as `function_name Int in register`, a register the allocator chose
    /// and the line does not name; then each temporary that lives in the frame, the MIR's and the lowering's, which lie
    /// together after the names, at its offset, as `temporary Int @24 from Main.ck:4:9`, with the source it came from;
    /// then each parameter its caller passes on the stack, which lies in the caller's outgoing area, at its offset in
    /// the incoming area, as `function_name Int incoming @0`, or `incoming @0` for one the source does not name,
    /// followed by `in register` for one that lives in a register once it arrives. A slot in a register takes no byte
    /// of the frame, and each parameter passed on the stack is one word. The entry is declared where the function or
    /// the lambda is, and carries its call stack, the functions of <paramref name="lir"/> its deepest chain reaches.
    /// </summary>
    private MemoryEntry Frame(IrProgram lir, IrFunction function)
    {
        var frame = function.Frame;
        IEnumerable<MemoryPart> outgoing = frame.Outgoing == 0
            ? []
            : [new($"{Outgoing} @0 ({Number(frame.Outgoing)})", new(MemorySlotKind.Outgoing, Outgoing, string.Empty, 0, frame.Outgoing, [], null))];
        var named = new List<MemoryPart>();
        var temporaries = new List<MemoryPart>();
        foreach (var local in frame.Locals)
        {
            if (frame.Passed.ContainsKey(local.Slot))
            {
                continue;
            }

            var offset = frame.Offsets[local.Slot.Index];
            if (local.Label is { } name)
            {
                named.Add(NamedPart(local, name, offset));
                continue;
            }

            if (offset is { } at)
            {
                temporaries.Add(TemporaryPart(local, at));
            }
        }

        var incoming = new List<MemoryPart>();
        foreach (var passed in frame.Passed.OrderBy(each => each.Value))
        {
            var arrives = frame.Registers.ContainsKey(passed.Key);
            var text = $"{Incoming} @{Number(passed.Value)}{(arrives ? $" {InRegister}" : string.Empty)}";
            var home = frame.Locals[passed.Key.Index];
            var kind = arrives ? MemorySlotKind.IncomingRegister : MemorySlotKind.Incoming;
            if (home.Label is { } name)
            {
                incoming.Add(new MemoryPart($"{name} {home.Written} {text}", new(kind, name, home.Written, passed.Value, Word.Bytes, [], null)));
            }
            else
            {
                incoming.Add(new MemoryPart(text, new(kind, Incoming, string.Empty, passed.Value, Word.Bytes, [], null)));
            }
        }

        var label = Label(function);
        var entry = Entry(MemoryEntryKind.Frame, label, string.Empty, label, frame.Bytes, frame.Alignment, [.. outgoing, .. named, .. temporaries, .. incoming]);
        return entry with { Declared = function.Source, Calls = Calls(lir, function.Chain) };
    }

    /// <summary>
    /// The local <paramref name="local"/> the source names <paramref name="name"/>: at its <paramref name="offset"/> in
    /// the frame, as `main_total Int @8`, or in a register when it has none, as `main_total Int in register`.
    /// </summary>
    private MemoryPart NamedPart(IrLocal local, string name, int? offset)
    {
        if (offset is not { } at)
        {
            return new MemoryPart($"{name} {local.Written} {InRegister}", new(MemorySlotKind.Register, name, local.Written, 0, 0, [], null));
        }

        if (local.Type is not { } type)
        {
            throw new InvalidOperationException($"compiler bug: the local `{name}` holds a type the program's table does not hold");
        }

        TypeId? holds = _held.ContainsKey(type) ? type : null;
        return SlotPart(MemorySlotKind.Field, name, local.Written, at, type, local.Bytes, holds);
    }

    /// <summary>
    /// The temporary <paramref name="temporary"/> at <paramref name="offset"/>, as `temporary Int @24 from
    /// Main.ck:4:9`, with the bytes its type takes when it is no scalar, and the file, line and column of the source it
    /// came from: the work it holds a value of, or the node it was lowered from, `lowered from Main.ck:4:9`.
    /// </summary>
    private MemoryPart TemporaryPart(IrLocal temporary, int offset)
    {
        var place = _sink.Resolve(temporary.Source);
        var written = place.File.At(place.Span.Start);
        var from = temporary.Lowered ? $"{LoweredFrom} {written}" : $"{From} {written}";
        var at = $"{Temporary} {temporary.Written} @{Number(offset)}";
        TypeId? holds = null;
        if (temporary.Type is { } type && !_types[type].Scalar)
        {
            at = $"{at} ({Number(temporary.Bytes)})";
            holds = _held.ContainsKey(type) ? type : null;
        }

        var slot = new MemorySlot(MemorySlotKind.Temporary, Temporary, temporary.Written, offset, temporary.Bytes, [], holds) { From = from };
        return new MemoryPart($"{at} {from}", slot);
    }

    /// <summary>
    /// The actor whose state is <paramref name="state"/>, as the Supervisor registers it: the one object of the record
    /// the actor is, on cache lines of its own, as the layout layer lays it apart; each field at its offset, the ones the
    /// source writes, the one that marks it stopped and its mailboxes. Every type it names is one a reader steps into.
    /// </summary>
    private MemoryActor Actor(HirState state)
    {
        var type = new RecordType(state.Record.Name.Text);
        var layout = (RecordLayout)Of(type);
        var (size, alignment) = _layouts.Apart(_ids.Of(type));
        var fields = new List<MemoryField>();
        foreach (var (field, placed) in state.Fields.Zip(layout.Fields))
        {
            var held = field.Stored.Value;
            fields.Add(new MemoryField(field.Name.Text, held.ToString(), placed.Offset, Of(held).Size, Held(held)));
        }

        return new MemoryActor($"{ActorLabel}{state.Name.Text}", size, alignment, fields, size - layout.Size);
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
        return new MemoryEntry(kind, label, size, alignment, parts, $"{prefix}{line}", written);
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

    private IEnumerable<MemoryPart> Parts(CkType written, TypeLayout layout)
    {
        var type = DistinctType.Stored(written);
        if (layout is RecordLayout record && _types[_ids.Of(type)] is ConcreteRecord concrete)
        {
            return Padded(record.Fields.SelectMany((field, index) => FieldParts(concrete.Names[index], Written(type, concrete, index), field)), record.TailPadding);
        }

        if (layout is DataLayout data)
        {
            return DataParts(type is UnionType union ? union.Cases : _records.Find((DataType)type).Variants.Select(variant => (CkType)variant.Type), data);
        }

        return layout is BoundedLayout bounded
            ? BoundedParts(string.Empty, 0, (ListType)type, bounded, string.Empty, [new($"stride {Number(bounded.Stride)}", null)])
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
            var inside = BoundedParts($"{name}{Joiner}", field.Offset, (ListType)DistinctType.Stored(type), bounded, $"({Number(bounded.Capacity)} x {Number(bounded.Stride)})", []);
            var text = string.Join(PartSeparator, inside.Select(part => part.Text));
            return [new MemoryPart(text, new(MemorySlotKind.Field, name, type.ToString(), field.Offset, layout.Size, [], Held(type)))];
        }

        return [SlotPart(MemorySlotKind.Field, name, type.ToString(), field.Offset, field.Type, layout.Size, Held(type))];
    }

    /// <summary>
    /// The occupancy bits and the bytes they take, then the elements: a string's as its bytes and their count, any
    /// other list's as its items with <paramref name="itemsExtent"/> and then <paramref name="itemsAfter"/>. The items
    /// step into their element. A list that is a field of a record is one slot of the record, over these parts.
    /// </summary>
    private IEnumerable<MemoryPart> BoundedParts(string prefix, int offset, ListType type, BoundedLayout bounded,
        string itemsExtent, IEnumerable<MemoryPart> itemsAfter)
    {
        var (bitsOffset, bitsBytes) = bounded.Bits;
        var bits = new MemoryPart($"{prefix}{Bits} @{Number(offset + bitsOffset)} ({Number(bitsBytes)})",
            new(MemorySlotKind.Bits, $"{prefix}{Bits}", string.Empty, offset + bitsOffset, bitsBytes, [], null));
        var start = offset + bounded.ItemsOffset;
        var at = $"@{Number(start)}";
        if (type.HoldsText)
        {
            return [bits, new($"{prefix}{Bytes} {at} ({Number(bounded.Capacity)})",
                new(MemorySlotKind.Bytes, $"{prefix}{Bytes}", type.Element.ToString(), start, bounded.ItemsExtent, [], null))];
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
