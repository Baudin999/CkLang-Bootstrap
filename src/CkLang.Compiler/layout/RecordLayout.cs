namespace CkLang.Compiler.Layout;

/// <summary>
/// A record: its fields in source order at their offsets, field i being <c>Fields[i]</c>, never reordered, and the size
/// padded to its alignment.
/// </summary>
public sealed record RecordLayout(int Size, int Alignment, IReadOnlyList<FieldLayout> Fields, int TailPadding)
    : TypeLayout(Size, Alignment);
