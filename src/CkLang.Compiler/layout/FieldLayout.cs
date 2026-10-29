using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Layout;

/// <summary>One record field: its type, and its offset from the start of the record.</summary>
public sealed record FieldLayout(TypeId Type, int Offset);
