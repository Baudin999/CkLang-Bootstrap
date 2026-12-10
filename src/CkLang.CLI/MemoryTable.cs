using System.Globalization;
using CkLang.Compiler.Driver;

namespace CkLang.CLI;

/// <summary>
/// The second rendering of a <see cref="MemoryMap"/>, the one `ckc memory` prints to people, as `ckc memory --html`
/// draws the same map: each entry, a frame's call stack after it, the stack, each actor and the totals as a header and
/// a row per slot, in the order of the offsets, with a row of padding for each run of bytes no slot takes. A slot that holds a record, a data type or a
/// list has the slots of the type it holds indented under it, at its offset. A row's size is the bytes the slot takes
/// in its entry, so a slot in a register takes none. A frame's temporary ends its row with the source it came from. The
/// one-line form of <see cref="MemoryEntry.Text"/> is what the compiler tests check:
/// <code>
/// Reading   48 bytes, align 8
///
///   @0   count   Int as i64    8
///   @8   small   i8            1
///   @9   ·       padding       1
///
/// fn main   32 bytes, align 8
///
///   @0   main_values  List&lt;Int, size: 2&gt;    24
///   @24  temporary    Int                    8  from Main.ck:4:9
/// </code>
/// </summary>
public static class MemoryTable
{
    private const int LabelWidth = 8;
    private const string LabelGap = "  ";
    private const string ColumnGap = "  ";
    private const string SizeGap = "    ";
    private const string Indent = "  ";
    private const string Stack = "stack";
    private const string Calls = "calls";
    private const string Registered = "registered";
    private const string Memory = "memory";
    private const string Entry = "entry";
    private const string Crt = "crt";
    private const string Padding = "padding";
    private const string PaddingName = "·";
    private const string Occupancy = "occupancy";
    private const string Variant = "variant";

    private sealed record Cell(string Place, string Name, string Type, string Size, string From);

    /// <summary>
    /// The lines `ckc memory` prints for <paramref name="maps"/>, one per subject it was asked for: each block of each
    /// map a table, a blank line between them. A block is every entry, the stack when <paramref name="withStack"/>, every
    /// actor, then what the Supervisor registers and the whole memory when the program has actors.
    /// </summary>
    public static IEnumerable<string> Lines(IReadOnlyList<MemoryMap> maps, bool withStack)
    {
        var printed = false;
        foreach (var block in maps.SelectMany(map => Blocks(map, withStack)))
        {
            if (printed)
            {
                yield return string.Empty;
            }

            printed = true;
            foreach (var line in block)
            {
                yield return line;
            }
        }
    }

    private static IEnumerable<IReadOnlyList<string>> Blocks(MemoryMap map, bool withStack)
    {
        foreach (var entry in map.Entries)
        {
            var title = entry.Kind == MemoryEntryKind.Local ? $"{entry.Label}: {entry.Written}" : entry.Label;
            yield return Block(title, entry.Size, entry.Alignment, Slots(map, [.. entry.Parts.Select(part => part.Slot).OfType<MemorySlot>()], entry.Size));
            if (entry.Calls is { } calls)
            {
                yield return Block(Calls, calls.Bytes, null, ChainCells(calls.Functions));
            }
        }

        if (withStack)
        {
            yield return Block(Stack, map.Stack.Bytes, null, StackCells(map.Stack));
        }

        foreach (var actor in map.Actors)
        {
            var fields = actor.Fields.Select(field => new MemorySlot(MemorySlotKind.Field, field.Name, field.Type, field.Offset, field.Size, [], field.Holds));
            yield return Block(actor.Label, actor.Size, actor.Alignment, Slots(map, [.. fields], actor.Size));
        }

        if (map.Actors.Count != 0)
        {
            yield return Block(Registered, map.Registered, null, [.. map.Actors.Select(actor => Part(actor.Label, string.Empty, actor.Size))]);
            yield return Block(Memory, map.Whole, null, [Part(Stack, string.Empty, map.Stack.Bytes), Part(Registered, string.Empty, map.Registered)]);
        }
    }

    /// <summary>
    /// The rows of <paramref name="slots"/>, which lie in an entry of <paramref name="size"/> bytes that starts
    /// <paramref name="start"/> bytes in: each slot at its offset, a data type's payload left out, which every variant
    /// lies over, the slots a slot holds under it, and the slots that lie in no byte of the entry after them.
    /// </summary>
    private static List<Cell> Slots(MemoryMap map, IReadOnlyList<MemorySlot> slots, int size, int start = 0, int depth = 0)
    {
        var cells = new List<Cell>();
        var placed = slots.Where(slot => slot.InEntry && slot.Kind != MemorySlotKind.Payload).OrderBy(slot => slot.Offset).ToList();
        var reached = start;
        foreach (var slot in placed)
        {
            if (start + slot.Offset > reached)
            {
                cells.Add(Row(MemorySlotKind.Field, reached, PaddingName, Padding, start + slot.Offset - reached, depth, null));
                reached = start + slot.Offset;
            }

            cells.Add(Row(slot.Kind, start + slot.Offset, slot.Name, TypeText(slot), slot.Size, depth, slot.From));
            if (slot.Kind is MemorySlotKind.Field or MemorySlotKind.Variant && slot.Holds is { } held)
            {
                var inside = map.Types[held];
                cells.AddRange(Slots(map, [.. inside.Parts.Select(part => part.Slot).OfType<MemorySlot>()], inside.Size, start + slot.Offset, depth + 1));
            }

            reached = Math.Max(reached, start + slot.Offset + slot.Size);
        }

        if (placed.Count != 0 && start + size > reached)
        {
            cells.Add(Row(MemorySlotKind.Field, reached, PaddingName, Padding, start + size - reached, depth, null));
        }

        cells.AddRange(slots.Where(slot => !slot.InEntry)
            .Select(slot => Row(slot.Kind, slot.Offset, slot.Name, TypeText(slot), slot.Size, depth, slot.From)));
        return cells;
    }

    private static Cell Row(MemorySlotKind kind, int offset, string name, string type, int size, int depth, string? from)
    {
        var place = kind switch
        {
            MemorySlotKind.Register => "register",
            MemorySlotKind.Incoming => Text($"in @{offset}"),
            MemorySlotKind.IncomingRegister => Text($"in @{offset}, register"),
            _ => Text($"@{offset}"),
        };
        return new Cell(place, $"{string.Concat(Enumerable.Repeat(Indent, depth))}{name}", type, Text($"{size}"), from ?? string.Empty);
    }

    private static string TypeText(MemorySlot slot) => slot.Kind switch
    {
        MemorySlotKind.Bits => Occupancy,
        MemorySlotKind.Variant => Variant,
        MemorySlotKind.Items => Text($"{slot.Type} x {slot.Elements.Count}"),
        _ => slot.Type,
    };

    private static List<Cell> StackCells(MemoryStack stack)
    {
        var cells = new List<Cell> { Part(Entry, string.Empty, stack.EntryBytes) };
        cells.AddRange(ChainCells(stack.Deepest.Select(index => stack.Functions[index])));
        cells.Add(Part(Crt, string.Empty, stack.CrtBytes));
        return cells;
    }

    /// <summary>A row for each function of a chain, the bytes all its frames on the chain take.</summary>
    private static List<Cell> ChainCells(IEnumerable<MemoryFunction> chain)
    {
        var cells = new List<Cell>();
        foreach (var function in chain)
        {
            var frames = function.Frames == 1 ? string.Empty : Text($"{function.Frames} frames of {function.StackBytes}");
            cells.Add(Part(function.Label, frames, function.StackBytes * function.Frames));
        }

        return cells;
    }

    private static Cell Part(string name, string type, long size) => new(string.Empty, name, type, Text($"{size}"), string.Empty);

    private static List<string> Block(string title, long size, int? alignment, List<Cell> cells)
    {
        var head = alignment is { } aligned ? Text($"{size} bytes, align {aligned}") : Text($"{size} bytes");
        var lines = new List<string> { $"{title.PadRight(LabelWidth)}{LabelGap}{head}" };
        if (cells.Count == 0)
        {
            return lines;
        }

        var place = cells.Max(cell => cell.Place.Length);
        var name = cells.Max(cell => cell.Name.Length);
        var type = cells.Max(cell => cell.Type.Length);
        var width = cells.Max(cell => cell.Size.Length);
        lines.Add(string.Empty);
        foreach (var cell in cells)
        {
            var where = place == 0 ? string.Empty : $"{cell.Place.PadRight(place)}{ColumnGap}";
            var line = $"{Indent}{where}{cell.Name.PadRight(name)}{ColumnGap}{cell.Type.PadRight(type)}{SizeGap}{cell.Size.PadLeft(width)}{ColumnGap}{cell.From}";
            lines.Add(line.TrimEnd());
        }

        return lines;
    }

    private static string Text(FormattableString text) => text.ToString(CultureInfo.InvariantCulture);
}
