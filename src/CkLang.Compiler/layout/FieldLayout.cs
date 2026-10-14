using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Layout;

/// <summary>One record field: its name, its type, and its offset from the start of the record.</summary>
public sealed record FieldLayout(string Name, CkType Type, int Offset);
