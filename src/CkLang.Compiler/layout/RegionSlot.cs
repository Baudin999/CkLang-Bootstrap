using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Layout;

/// <summary>
/// One value a function stores: a named local, or a temporary of lowering when <see cref="Name"/> is null. A temporary
/// lives from the tick <see cref="Born"/> to the tick it <see cref="Dies"/>, as lowering counts them, and shares its
/// slot with any temporary of the same layout whose life does not overlap its own.
/// </summary>
public sealed record RegionSlot(string? Name, CkType Type, int Born, int Dies);
