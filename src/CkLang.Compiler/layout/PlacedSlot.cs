using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Layout;

/// <summary>A slot at its offset from the start of its function's region.</summary>
public sealed record PlacedSlot(string? Name, CkType Type, int Offset);
