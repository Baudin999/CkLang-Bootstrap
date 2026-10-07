using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Layout;

/// <summary>
/// The one place the compiler knows sizes, alignments and offsets; every later phase asks here. Every field gets its
/// natural alignment, fields keep their source order, and a record's size is rounded up to its most-aligned field. A
/// data value holds its tag and then its variant.
/// </summary>
public sealed class Layouts : ICkTypeVisitor<TypeLayout>
{
    private readonly RecordSet _records;
    private readonly Dictionary<CkType, TypeLayout> _known = [];
    private readonly HashSet<CkType> _inProgress = [];

    public Layouts(RecordSet records)
    {
        _records = records;
    }

    /// <summary>
    /// The layout of every data type, every record and every local, computed now so a type that holds itself is
    /// refused. A data type comes first, so a variant is always met through its data type.
    /// </summary>
    public static Layouts Of(CheckedProgram program)
    {
        var layouts = new Layouts(program.Records);
        foreach (var data in program.Records.Data)
        {
            layouts.Of(data.Type);
        }

        foreach (var record in program.Records.All)
        {
            layouts.Of(record.Type);
        }

        foreach (var local in program.Locals)
        {
            layouts.Of(program.Stored.Of(local.Declaration));
        }

        return layouts;
    }

    /// <summary>The region of one function, from the slots lowering made for it.</summary>
    public RegionLayout Region(string function, IReadOnlyList<RegionSlot> slots) =>
        LayoutRules.Region(function, [.. slots.Select(slot => (slot, Of(slot.Type)))]);

    /// <summary>The image: every function's region, placed one after another.</summary>
    public static ImageLayout Image(IReadOnlyList<RegionLayout> regions) => LayoutRules.Image(regions);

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

    /// <summary>A scalar takes the bytes that hold the bits its Floor leaf declares, aligned to its own size.</summary>
    public TypeLayout VisitInteger(IntegerType integer) => LayoutRules.Scalar(integer.Bits);

    public TypeLayout VisitBool(BoolType truth) => LayoutRules.Scalar(truth.Bits);

    public TypeLayout VisitList(ListType list) =>
        LayoutRules.Bounded(Of(list.Element), list.StoredCapacity);

    public TypeLayout VisitRecord(RecordType record) =>
        LayoutRules.Record([.. _records.Find(record).Fields.Select(field => (field, Of(field.Type)))]);

    public TypeLayout VisitData(DataType data) =>
        LayoutRules.Data([.. _records.Find(data).Variants.Select(variant => (variant.Type, Of(variant.Type)))]);

    /// <summary>Only a record or a data type can hold itself: a list holds no type of its own name.</summary>
    private DiagnosticException HoldsItself(CkType type)
    {
        if (type is DataType data)
        {
            var union = _records.Find(data).Declaration;
            return HoldsItself(type, union.File, union.Name.Span);
        }

        var record = _records.Find(type as RecordType
            ?? throw new InvalidOperationException($"`{type}` holds itself, and only a record or a data type can")).Declaration;
        return HoldsItself(type, record.File, record.Name.Span);
    }

    private static DiagnosticException HoldsItself(CkType type, SourceText file, TextSpan name) =>
        new DiagnosticException(file, name, $"`{type}` holds itself, so it has no finite size",
            "A record or a data type cannot contain itself, directly or through another type or a list.");
}
