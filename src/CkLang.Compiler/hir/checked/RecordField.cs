using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>One field of a record: its name and its type.</summary>
public sealed record RecordField(string Name, CkType Type);
