using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Driver;

/// <summary>
/// A field of an actor's state: its name and type as the source writes them, the bytes and the alignment of the static
/// object that holds it, and <see cref="Holds"/>, the record, data type or list it holds, a key of
/// <see cref="MemoryMap.Types"/>, or null for a scalar.
/// </summary>
public sealed record MemoryField(string Name, string Type, int Size, int Alignment, TypeId? Holds);
