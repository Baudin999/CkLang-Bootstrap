using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Layout;

/// <summary>
/// The one place the compiler knows sizes, alignments and offsets; every later phase asks here. Every field gets its
/// natural alignment, fields keep their source order, and a record's size is rounded up to its most-aligned field.
/// </summary>
public sealed class Layouts : ICkTypeVisitor<TypeLayout>
{
    /// <summary>Bytes of `Int`, which is `i64`.</summary>
    private const int WordBytes = 8;

    /// <summary>Bytes of `i8`, of `Bool`, and of one byte of a string.</summary>
    private const int ByteBytes = 1;

    private static readonly IReadOnlyDictionary<string, int> IntegerBytes = new Dictionary<string, int>(StringComparer.Ordinal)
    {
        [IntegerType.IntName] = WordBytes,
        [IntegerType.I8Name] = ByteBytes,
    };

    private readonly RecordSet _records;
    private readonly Dictionary<CkType, TypeLayout> _known = [];
    private readonly HashSet<CkType> _inProgress = [];

    public Layouts(RecordSet records)
    {
        _records = records;
    }

    /// <summary>The layout of every record and every local, computed now so a record that holds itself is refused.</summary>
    public static Layouts Of(CheckedProgram program)
    {
        var layouts = new Layouts(program.Records);
        foreach (var record in program.Records.All)
        {
            layouts.Of(record.Type);
        }

        foreach (var local in program.Locals)
        {
            layouts.Of(local.Type);
        }

        return layouts;
    }

    /// <summary>The region of one function, from the slots lowering made for it.</summary>
    public RegionLayout Region(string function, IReadOnlyList<RegionSlot> slots) =>
        LayoutRules.Region(function, [.. slots.Select(slot => (slot, Of(slot.Type)))]);

    /// <summary>The layout of a type. A type met again while its own layout is being computed holds itself.</summary>
    public TypeLayout Of(CkType type)
    {
        if (_known.TryGetValue(type, out var known))
        {
            return known;
        }

        if (!_inProgress.Add(type))
        {
            throw HoldsItself(type);
        }

        var layout = type.Accept(this);
        _inProgress.Remove(type);
        _known[type] = layout;
        return layout;
    }

    public TypeLayout VisitInteger(IntegerType integer) => new(IntegerBytes[integer.Name], IntegerBytes[integer.Name]);

    public TypeLayout VisitBool(BoolType truth) => new(ByteBytes, ByteBytes);

    public TypeLayout VisitString(StringType text) => LayoutRules.Bounded(new TypeLayout(ByteBytes, ByteBytes), text.Capacity);

    public TypeLayout VisitList(ListType list) =>
        LayoutRules.Bounded(Of(list.Element), list.Capacity ?? throw new InvalidOperationException("a list without its capacity reached layout"));

    public TypeLayout VisitRecord(RecordType record) =>
        LayoutRules.Record([.. _records.Find(record).Fields.Select(field => (field, Of(field.Type)))]);

    /// <summary>Only a record can hold itself: a list or a string holds no type of its own name.</summary>
    private DiagnosticException HoldsItself(CkType type)
    {
        var declaration = _records.Find(type as RecordType
            ?? throw new InvalidOperationException($"`{type}` holds itself, and only a record can")).Declaration;
        return new DiagnosticException(declaration.File, declaration.Name.Span,
            $"the record `{type}` holds itself, so it has no finite size",
            "A record cannot contain itself, directly or through another record or a list.");
    }
}
