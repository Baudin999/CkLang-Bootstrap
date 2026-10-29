using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>A list that lies at <paramref name="At"/>, and its type.</summary>
public sealed record StoredList(MirPlace At, ListType Type);
