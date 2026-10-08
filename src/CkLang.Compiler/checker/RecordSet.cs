namespace CkLang.Compiler.Checker;

/// <summary>
/// Every checked record and data type, in source order. <see cref="All"/> holds the records, then the variants of the
/// data types, each a record of its own; a record is found by its type or its name, and a variant only through its
/// data type. The instantiations of the generic data types at concrete types follow the declared data types; the
/// checker makes more as it reads, and a specialisation names more, so each list is read when asked for.
/// <paramref name="instances"/> makes each instance and finds it, one at a type parameter among them.
/// </summary>
public sealed class RecordSet(IReadOnlyList<CheckedRecord> records, IReadOnlyList<CheckedData> data, TypeResolver instances)
{
    public IReadOnlyList<CheckedRecord> All => [.. records, .. Data.SelectMany(union => union.Variants)];

    public IReadOnlyList<CheckedData> Data => [.. data, .. instances.Instances];

    /// <summary>
    /// Every declared type: each data type followed by its variants, then the records. A variant is always met
    /// after its data type.
    /// </summary>
    public IReadOnlyList<CkType> Types =>
        [.. Data.SelectMany(union => union.Variants.Select(variant => (CkType)variant.Type).Prepend(union.Type)),
            .. records.Select(record => record.Type)];

    public CheckedRecord? Named(string name) => records.FirstOrDefault(record => record.Type.Name == name);

    public CheckedData? NamedData(string name) => Data.FirstOrDefault(union => union.Type == new DataType(name));

    /// <summary>The record <paramref name="type"/> is, a variant among them, or null when it is a type of another kind.</summary>
    public CheckedRecord? RecordOf(CkType type) => type is RecordType record ? Find(record) : null;

    public CheckedRecord Find(RecordType type) =>
        (type.Union is { } union ? Find(union).Variant(type.Variant!) : records.FirstOrDefault(record => record.Type == type))
        ?? throw new InvalidOperationException($"the checker let through the undeclared record `{type}`");

    /// <summary>The data type <paramref name="type"/> is, or null when it is a type of another kind.</summary>
    public CheckedData? DataOf(CkType type) => type is DataType data ? Find(data) : null;

    public CheckedData Find(DataType type) =>
        data.FirstOrDefault(union => union.Type == type) ?? instances.Instanced(type) ?? throw new InvalidOperationException($"the checker let through the undeclared data type `{type}`");
}
