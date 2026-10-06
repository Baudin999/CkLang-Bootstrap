namespace CkLang.Compiler.Layout;

/// <summary>A record: its fields in source order at their offsets, never reordered, and the size padded to its alignment.</summary>
public sealed record RecordLayout(int Size, int Alignment, IReadOnlyList<FieldLayout> Fields, int TailPadding)
    : TypeLayout(Size, Alignment)
{
    public FieldLayout Field(string name) =>
        Fields.FirstOrDefault(field => field.Name == name)
        ?? throw new InvalidOperationException($"the checker let through the unknown field `{name}`");
}
