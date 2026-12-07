using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;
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
    private const string Bits = "bits";
    private const string Bytes = "bytes";
    private const string Items = "items";
    private const string Joiner = ".";
    private const string Tag = "tag";
    private const string FunctionLabel = "fn ";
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
    /// are those of the one lowering of <see cref="Compilation.Lower"/>, the LIR the binary is emitted from, each frame
    /// labelled by the MIR function it is lowered from. The map is null when the pipeline refuses the program, or a type
    /// it names lies past the reach, the refusal reported into the project's sink. The lowering comes first: it reaches
    /// the instances of generic data the records list.
    /// </summary>
    public static MemoryMap? Map(CheckedProject project, HirFn root, string? subject)
    {
        if (Compilation.Lower(project) is not { } lowering)
        {
            return null;
        }

        var index = project.Roots.ToList().IndexOf(root);
        return Boundary.Run(project.Sink, () => Report(project.Program, project.Main, lowering, index, subject, project.Sink));
    }

    private static MemoryMap Report(CheckedProgram program, HirFn main, Lowering lowering, int root, string? subject, ErrorSink sink)
    {
        var (ids, mir, lir) = lowering;
        var frames = mir.Functions.Select((function, index) => (Function: function, lir.Functions[index].Frame))
            .Where(each => subject is null || each.Function.Name.Name == subject).ToList();
        var records = program.Records.All.Where(record => subject is null || record.Type.Name == subject)
            .Select(record => (record.Type.Name, (CkType)record.Type, record.Declaration.Span.Id));
        var data = program.Records.Data.Where(union => subject is null || union.Type.Name == subject).Select(union => (union.Type.Name, (CkType)union.Type, union.Declaration.Id));
        var names = new FunctionNames(program.Hir, main);
        var locals = program.Locals.Select(local => (Label: $"{names.Of(local.Function, local.Lambda).Label}{Joiner}{local.Name.Text}", local.Name, local.Type,
                At: local.Declaration.Binding.Type.Id))
            .Where(local => subject is null || local.Name.Text == subject || local.Label == subject).ToList();
        List<(string Label, CkType Type, SourceId At)> types = [.. records, .. data];
        foreach (var type in types.Select(each => each.Type).Concat(locals.Select(local => local.Type)))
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

        entries.AddRange(frames.Select(each => report.Frame(each.Function, each.Frame)));
        return new MemoryMap(entries, report._held, Stack(mir, lir, lir.Roots[root]));
    }

    /// <summary>
    /// The stack the lowering into LIR counted for the run of <paramref name="lir"/> that starts at <paramref
    /// name="root"/>, which that run reserves, each function labelled as <paramref name="mir"/> names it: what the
    /// root's entry takes, the bytes each frame takes and the frames of it the deepest chain holds at once.
    /// </summary>
    private static MemoryStack Stack(MirProgram mir, IrProgram lir, IrRoot root)
    {
        var stack = root.Stack;
        IReadOnlyList<MemoryFunction> functions = [.. mir.Functions.Select((function, index) =>
            new MemoryFunction(Label(function), lir.Functions[index].Frame.StackBytes, stack.Frames[index]))];
        return new MemoryStack(functions, stack.Deepest, root.Entry.Frame.StackBytes, IrTarget.CrtBytes, stack.Bytes);
    }

    /// <summary>
    /// The label of a function, its name's: `fn first`, `fn keep&lt;Point&gt;`, `fn count&lt;isOdd&gt;`,
    /// `fn Area&lt;Rect&gt;::area`, `fn main.lambda1`.
    /// </summary>
    private static string Label(MirFunction function) => $"{FunctionLabel}{function.Name.Label}";

    /// <summary>
    /// The frame of an instance of <paramref name="function"/>, <paramref name="frame"/>, as the layout layer laid it out
    /// once the lowering into LIR allocated its registers: its outgoing area, where its calls pass the words past the
    /// registers, at its base; each named slot as `function_name`, where it lives: at its offset in the frame, as
    /// `function_name Int @8`, or in a register, which takes no byte of the frame, as `function_name Int in register`, a
    /// register the allocator chose and the line does not name; then the temporaries that live in the frame, the MIR
    /// builder's and the lowering's, which lie together after the names, as one span; then
    /// each parameter its caller passes on the stack, which lies in the caller's outgoing area, at its offset in the
    /// incoming area, as `function_name Int incoming @0`, or `incoming @0` for one the source does not name, followed by
    /// `in register` for one that lives in a register once it arrives.
    /// </summary>
    private MemoryEntry Frame(MirFunction function, IrFrame frame)
    {
        IEnumerable<MemoryPart> outgoing = frame.Outgoing == 0
            ? []
            : [new($"{Outgoing} @0 ({Number(frame.Outgoing)})", new(MemorySlotKind.Outgoing, Outgoing, string.Empty, 0, frame.Outgoing, [], null))];
        var homes = frame.Homes.ToDictionary(home => home.Slot, home => home.Bytes);
        var named = new List<MemoryPart>();
        for (var index = 0; index < function.Locals.Count; index++)
        {
            var local = function.Locals[index];
            if (local.Name is not { } given || frame.Passed.ContainsKey(new IrSlot(index)))
            {
                continue;
            }

            var slot = function.Name.Slot(given);
            if (frame.Offsets[index] is { } offset)
            {
                TypeId? holds = _held.ContainsKey(local.Type) ? local.Type : null;
                named.Add(SlotPart(MemorySlotKind.Field, slot, local.Written, offset, local.Type, homes[new IrSlot(index)], holds));
            }
            else
            {
                named.Add(new MemoryPart($"{slot} {local.Written} {InRegister}", null));
            }
        }

        var temporaries = frame.Offsets.Where((_, index) => index >= function.Locals.Count || function.Locals[index].Name is null).OfType<int>().ToList();
        IEnumerable<MemoryPart> span = temporaries.Count == 0
            ? []
            : [new($"{Temporaries} @{Number(temporaries.Min())} ({Number(frame.Bytes - temporaries.Min())})",
                new(MemorySlotKind.Temporaries, Temporaries, string.Empty, temporaries.Min(), frame.Bytes - temporaries.Min(), [], null))];
        var incoming = frame.Passed.OrderBy(passed => passed.Value).Select(passed =>
        {
            var arrives = $"{Incoming} @{Number(passed.Value)}{(frame.Registers.ContainsKey(passed.Key) ? $" {InRegister}" : string.Empty)}";
            return new MemoryPart(function.Locals[passed.Key.Index] is { Name: { } local } declared
                ? $"{function.Name.Slot(local)} {declared.Written} {arrives}"
                : arrives, null);
        });
        var label = Label(function);
        return Entry(MemoryEntryKind.Frame, label, string.Empty, label, frame.Bytes, frame.Alignment, [.. outgoing, .. named, .. span, .. incoming]);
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
        if (layout is RecordLayout record && type is RecordType declared)
        {
            var fields = _records.Find(declared).Fields;
            return Padded(fields.Zip(record.Fields).SelectMany(field => FieldParts(field.First.Name, field.First.Type, field.Second)), record.TailPadding);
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
