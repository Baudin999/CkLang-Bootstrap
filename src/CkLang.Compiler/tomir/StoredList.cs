using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>A list that lies at <paramref name="At"/>: its type, and the layout the layout layer gives it.</summary>
public sealed record StoredList(MirLocation At, ListType Type, BoundedLayout Layout);
