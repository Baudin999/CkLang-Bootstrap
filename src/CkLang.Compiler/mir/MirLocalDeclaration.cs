using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Mir;

/// <summary>One local of a function's frame: the name the source gives it, or null for a temporary, and its type.</summary>
public sealed record MirLocalDeclaration(string? Name, CkType Type);
