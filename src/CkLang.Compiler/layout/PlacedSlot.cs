using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Layout;

/// <summary>
/// A slot at its offset from the base of its function's frame: a named local, or a temporary when <see cref="Name"/> is
/// null, and the type the source gives the value it holds.
/// </summary>
public sealed record PlacedSlot(string? Name, CkType Type, int Offset);
