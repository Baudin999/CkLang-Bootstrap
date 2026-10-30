using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Every checked record and data type, in source order. <see cref="All"/> holds the records, then the variants of the
/// data types, each a record of its own; a record is found by its type or its name, and a variant only through its
/// data type. The instantiations of the generic records and data types at concrete types follow the declared ones; the
/// checker makes more as it reads, and a specialisation names more, so each list is read when asked for. The resolver
/// it holds makes each instance and finds it, one at a type parameter among them. A declaration the checker refused
/// is absent, and a type of it stops what reads it, the refusal reported once.
/// </summary>
public sealed class RecordSet(IReadOnlyList<CheckedRecord> records, IReadOnlyList<CheckedData> data, IReadOnlyList<IHirValueType> generic,
    TypeResolver instances)
{
    public IReadOnlyList<CheckedRecord> All => [.. Records, .. Data.SelectMany(union => union.Variants)];

    public IReadOnlyList<CheckedData> Data => [.. data, .. instances.Instances.OfType<CheckedData>()];

    /// <summary>Every record a program declares, then each instance of a generic one at concrete types.</summary>
    private IReadOnlyList<CheckedRecord> Records => [.. records, .. instances.Instances.OfType<CheckedRecord>()];

    /// <summary>
    /// Every declared type: each data type followed by its variants, then the records. A variant is always met
    /// after its data type.
    /// </summary>
    public IReadOnlyList<CkType> Types =>
        [.. Data.SelectMany(union => union.Variants.Select(variant => (CkType)variant.Type).Prepend(union.Type)),
            .. Records.Select(record => record.Type)];

    /// <summary>The record of this name that declares no type parameters, or null.</summary>
    public CheckedRecord? Named(string name) => records.FirstOrDefault(record => record.Type.Name == name);

    public CheckedData? NamedData(string name) => Data.FirstOrDefault(union => union.Type == new DataType(name));

    /// <summary>The generic record or data type of this name, as `Pair` or `Option`, or null.</summary>
    public IHirValueType? Generic(string name) => generic.FirstOrDefault(declared => declared.Head.Name.Text == name);

    /// <summary>The record <paramref name="type"/> is, a variant among them, or null when it is a type of another kind.</summary>
    public CheckedRecord? RecordOf(CkType type) => type is RecordType record ? Find(record) : null;

    public CheckedRecord Find(RecordType type) =>
        (type.Union is { } union ? Find(union).Variant(type.Variant!)
            : instances.Instanced(type, Generic) as CheckedRecord ?? records.FirstOrDefault(record => record.Type == type))
        ?? throw new ReportedRefusal();

    /// <summary>The data type <paramref name="type"/> is, or null when it is a type of another kind.</summary>
    public CheckedData? DataOf(CkType type) => type is DataType union ? Find(union) : null;

    public CheckedData Find(DataType type) =>
        instances.Instanced(type, Generic) as CheckedData ?? data.FirstOrDefault(union => union.Type == type) ?? throw new ReportedRefusal();
}
