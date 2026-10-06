namespace CkLang.Compiler.Checker;

/// <summary>Every checked record, in source order, found by its type or its name.</summary>
public sealed class RecordSet(IReadOnlyList<CheckedRecord> all)
{
    public IReadOnlyList<CheckedRecord> All { get; } = all;

    public CheckedRecord? Named(string name) => All.FirstOrDefault(record => record.Type.Name == name);

    public CheckedRecord Find(RecordType type) =>
        Named(type.Name) ?? throw new InvalidOperationException($"the checker let through the undeclared record `{type}`");
}
