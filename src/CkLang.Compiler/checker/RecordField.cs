namespace CkLang.Compiler.Checker;

/// <summary>One field of a record: its name and its type.</summary>
public sealed record RecordField(string Name, CkType Type);
