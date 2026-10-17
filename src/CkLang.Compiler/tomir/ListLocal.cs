using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>A list stored in <paramref name="Local"/>: its type, and the layout the layout layer gives it.</summary>
public sealed record ListLocal(MirLocal Local, ListType Type, BoundedLayout Layout);
