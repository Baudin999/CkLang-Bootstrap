namespace CkLang.Compiler.Layout;

/// <summary>A slot at its offset from the base of its function's frame: a named local, or a temporary when <see cref="Name"/> is null.</summary>
public sealed record PlacedSlot(string? Name, int Offset);
