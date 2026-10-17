using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;

namespace CkLang.Compiler.ToMir;

/// <summary>A list that lies at <paramref name="At"/>: its type, and the layout the layout layer gives it.</summary>
public sealed record StoredList(Aggregate At, ListType Type, BoundedLayout Layout);
