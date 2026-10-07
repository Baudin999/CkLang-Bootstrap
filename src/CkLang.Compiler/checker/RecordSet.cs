namespace CkLang.Compiler.Checker;

/// <summary>
/// Every checked record and data type, in source order. <see cref="All"/> holds the records, then the variants of the
/// data types, each a record of its own; a record is found by its type or its name, and a variant only through its
/// data type.
/// </summary>
public sealed class RecordSet(IReadOnlyList<CheckedRecord> records, IReadOnlyList<CheckedData> data)
{
    public IReadOnlyList<CheckedRecord> All { get; } = [.. records, .. data.SelectMany(union => union.Variants)];

    public IReadOnlyList<CheckedData> Data { get; } = data;

    /// <summary>
    /// Every declared type: each data type followed by its variants, then the records. A variant is always met
    /// after its data type.
    /// </summary>
    public IReadOnlyList<CkType> Types { get; } =
        [.. data.SelectMany(union => union.Variants.Select(variant => (CkType)variant.Type).Prepend(union.Type)),
            .. records.Select(record => record.Type)];

    public CheckedRecord? Named(string name) => records.FirstOrDefault(record => record.Type.Name == name);

    public CheckedData? NamedData(string name) => Data.FirstOrDefault(union => union.Type.Name == name);

    public CheckedRecord Find(RecordType type) =>
        All.FirstOrDefault(record => record.Type == type)
        ?? throw new InvalidOperationException($"the checker let through the undeclared record `{type}`");

    public CheckedData Find(DataType type) =>
        NamedData(type.Name) ?? throw new InvalidOperationException($"the checker let through the undeclared data type `{type}`");
}
