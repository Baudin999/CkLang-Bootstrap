using CkLang.Compiler.Checker;

namespace CkLang.Compiler.Layout;

/// <summary>One value a function stores: a named local, or a temporary of lowering when <see cref="Name"/> is null.</summary>
public sealed record RegionSlot(string? Name, CkType Type);
