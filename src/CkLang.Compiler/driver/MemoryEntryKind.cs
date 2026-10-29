namespace CkLang.Compiler.Driver;

/// <summary>What an entry of the memory report lays out: a type, a record and a data type's variant among them, a local, or a function's frame.</summary>
public enum MemoryEntryKind
{
    Type,
    Local,
    Frame,
}
